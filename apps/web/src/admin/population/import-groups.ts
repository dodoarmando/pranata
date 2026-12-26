import {
	ImportCode,
	type ImportLine,
	type RefusedFamily,
} from "@/api/generated/model";

// What a report of hundreds of lines is read by: the reasons, each once.

export interface RefusedGroup {
	code: ImportCode;
	// One place, unless the reason is the place itself.
	places: { name: string; families: RefusedFamily[] }[];
}

// These are settled for many Families at once, in Wilayah or with one word, so
// they come before the Families that have to be typed one by one.
export const SETTLED_TOGETHER: readonly ImportCode[] = [
	"rt_unknown",
	"rt_inactive",
	"hamlet_unknown",
	"hamlet_needed",
	"relationship_unknown",
];
const ORDER = [...new Set([...SETTLED_TOGETHER, ...Object.values(ImportCode)])];

/** Whether a reason is about the place, so that Wilayah may settle it. */
export function isAboutPlace(code: ImportCode): boolean {
	return code === "rt_unknown" || code === "rt_inactive";
}

function byCode<Item>(
	items: readonly Item[],
	codeOf: (item: Item) => ImportCode,
): [ImportCode, Item[]][] {
	const groups = new Map<ImportCode, Item[]>();
	for (const item of items) {
		const code = codeOf(item);
		const group = groups.get(code);
		if (group) group.push(item);
		else groups.set(code, [item]);
	}
	return [...groups].sort(([a], [b]) => ORDER.indexOf(a) - ORDER.indexOf(b));
}

// With RWs the Hamlet does not lead to the place, and a file spells it in
// several ways: "RT 009 RW 001 MAWAR" and "RT 009 RW 001 Dsn. Mawar" are one.
function placesOf(
	families: readonly RefusedFamily[],
	hasRw: boolean,
): RefusedGroup["places"] {
	const places = new Map<string, RefusedGroup["places"][number]>();
	for (const family of families) {
		const { place } = family;
		const key = (hasRw && /^RT \S+ RW \S+/.exec(place)?.[0]) || place;
		const known = places.get(key);
		if (known) known.families.push(family);
		else places.set(key, { name: place, families: [family] });
	}
	return [...places.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/**
 * The refused Families by what stops each of them first. `hasRw` says whether
 * the Village has RWs.
 */
export function refusedGroups(
	refused: readonly RefusedFamily[],
	hasRw: boolean,
): RefusedGroup[] {
	// The API gives every refused Family its reasons, the first of them first.
	const first = ({ problems }: RefusedFamily) => problems[0];
	// A line of totals leads to no RT either, but none should be made for it.
	const codeOf = (family: RefusedFamily) =>
		family.draft.members.some(({ name }) => name)
			? (first(family)?.code ?? "name_missing")
			: "name_missing";
	return byCode(refused, codeOf).map(([code, families]) => {
		if (isAboutPlace(code)) return { code, places: placesOf(families, hasRw) };
		if (code === "person_twice" || code === "family_twice") {
			// Whoever is there twice is compared, and the file may have a thousand
			// rows between the two.
			const name = (family: RefusedFamily) => first(family)?.name ?? "";
			families.sort((a, b) =>
				name(a).localeCompare(name(b), "id", { sensitivity: "base" }),
			);
		}
		return { code, places: [{ name: "", families }] };
	});
}

/** Each person once per code: two of their fields may have the same trouble. */
export function eachOnce(lines: readonly ImportLine[]): ImportLine[] {
	const seen = new Map(lines.map((line) => [`${line.row} ${line.code}`, line]));
	return [...seen.values()];
}

/** The notes by what they say. */
export function noteGroups(
	notes: readonly ImportLine[],
): { code: ImportCode; lines: ImportLine[] }[] {
	return byCode(eachOnce(notes), ({ code }) => code).map(([code, lines]) => ({
		code,
		lines,
	}));
}
