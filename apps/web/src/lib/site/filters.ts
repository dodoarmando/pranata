import type { PublicCategory } from "@/api/public/model";
import type { Chip } from "@/components/site/chips";

// What the list pages' filters share. No API client here: the chips render in
// the browser too.

// Whether the list can show the asked Category; no Category asks for all.
export function knownCategory(
	categories: PublicCategory[],
	id: string | undefined,
): boolean {
	return !id || categories.some((c) => c.id === id);
}

// "Semua", then one chip per Category.
export function categoryChips(
	categories: PublicCategory[],
	href: (id?: string) => string,
): Chip[] {
	return [
		{ key: "", label: "Semua", href: href() },
		...categories.map((c) => ({ key: c.id, label: c.name, href: href(c.id) })),
	];
}

const YEAR = /^\d{4}$/;

// The year a filter asks for, or "" for anything that is not four digits.
export function yearParam(value: string | undefined): string {
	return value && YEAR.test(value) ? value : "";
}
