// Invented residents for the demo and e2e seeds (D-90): Families as the family
// form sends them, the same for the same input. Every name is a made-up
// combination of common Indonesian names, and every NIK and family card number
// starts with 99, which no province has.
import { createHash } from "node:crypto";
import type {
	Education,
	FamilyInput,
	MaritalStatus,
	MemberInput,
	Relationship,
	Religion,
	Sex,
} from "../src/api/generated/model";

const MALE = [
	"Ahmad",
	"Bambang",
	"Dedi",
	"Eko",
	"Fajar",
	"Hendra",
	"Irwan",
	"Joko",
	"Rizal",
	"Slamet",
	"Wahyu",
	"Yanto",
];
const FEMALE = [
	"Ani",
	"Dewi",
	"Fitri",
	"Indah",
	"Lina",
	"Maya",
	"Nurul",
	"Ratna",
	"Rina",
	"Sari",
	"Wati",
	"Yuni",
];
const FAMILY_NAMES = [
	"Saputra",
	"Pratama",
	"Wijaya",
	"Hidayat",
	"Kurniawan",
	"Siregar",
	"Nasution",
	"Santoso",
	"Setiawan",
	"Maulana",
];
const SECOND_NAMES = [
	"Lestari",
	"Wulandari",
	"Rahayu",
	"Puspita",
	"Handayani",
	"Safitri",
	"Anggraini",
	"Kusuma",
];
const BIRTH_PLACES = ["Pekanbaru", "Medan", "Padang", "Surakarta", "Palembang"];
const STREETS = ["Jl. Melati", "Jl. Kenanga", "Jl. Cendana", "Jl. Poros"];

// Ages are counted from here, not from the day the seed runs, so that a second
// run sends the same Families.
const AS_OF = Date.UTC(2026, 10, 1);
const DAY = 86_400_000;
const OLDEST = 90;

// Which of them leave something to be done, so the screens show it.
const without = {
	cardNumber: (family: number) => family % 19 === 4,
	nik: (person: number) => person % 29 === 7,
	// A NIK of another day than the birth date.
	fittingNik: (person: number) => person % 37 === 11,
};

// Regions no other seed or test starts a number with. 9998 is
// load/residents.sql's.
export const CARD_REGION = "990101";
export const NIK_REGION = "990201";

/** `0` to `below - 1`, the same for the same `key`. */
function chooser(key: string) {
	let step = 0;
	return (below: number): number =>
		createHash("sha256").update(`${key}:${step++}`).digest().readUInt32BE(0) %
		below;
}

/** A version 4 UUID that the same `key` always gives. */
export function idOf(key: string): string {
	const hex = createHash("sha256").update(key).digest("hex");
	const variant = "89ab"[Number.parseInt(hex.charAt(16), 16) % 4];
	return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-4${hex.slice(13, 16)}-${variant}${hex.slice(17, 20)}-${hex.slice(20, 32)}`;
}

/** A region, a date as a NIK writes it and a serial. */
export function number16(
	region: string,
	birthDate: string,
	female: boolean,
	serial: number,
): string {
	const [year = "", month = "", day = ""] = birthDate.split("-");
	const raised = String(Number(day) + (female ? 40 : 0)).padStart(2, "0");
	return `${region}${raised}${month}${year.slice(2)}${String(serial).padStart(4, "0")}`;
}

type Person = {
	relationship: Relationship;
	sex: Sex;
	age: number;
	name: string;
	marital: MaritalStatus;
	father: string;
	mother: string;
};

/** The people of one Family, its head first. */
function household(pick: (below: number) => number, family: number): Person[] {
	const one = (list: readonly string[]) => list[pick(list.length)] as string;
	const man = (last: string) => `${one(MALE)} ${last}`;
	const woman = () => `${one(FEMALE)} ${one(SECOND_NAMES)}`;
	const last = one(FAMILY_NAMES);
	const parents = () => ({
		father: man(one(FAMILY_NAMES)),
		mother: woman(),
	});

	const widow = family % 9 === 5;
	const headAge = 23 + pick(widow ? 55 : 45);
	const married = !widow && family % 11 !== 8;
	const head: Person = {
		relationship: "head",
		sex: widow ? "female" : "male",
		age: headAge,
		name: widow ? woman() : man(last),
		marital: widow ? "widowed" : married ? "married" : "single",
		...parents(),
	};
	const people = [head];
	let spouse: Person | undefined;
	if (married) {
		spouse = {
			relationship: "wife",
			sex: "female",
			age: Math.max(19, headAge - pick(7)),
			name: woman(),
			marital: "married",
			...parents(),
		};
		people.push(spouse);
	}
	if (married || widow) {
		const oldestChild = (spouse?.age ?? headAge) - 19;
		for (let n = pick(4); n > 0; n--) {
			const age = pick(Math.min(oldestChild, 30) + 1);
			const female = pick(2) === 0;
			people.push({
				relationship: "child",
				sex: female ? "female" : "male",
				age,
				name: female ? woman() : man(last),
				marital: "single",
				father: widow ? man(last) : head.name,
				mother: widow ? head.name : (spouse?.name ?? woman()),
			});
		}
	}
	// A newborn and somebody's old mother, so that both ends of the ages are
	// in every run of some size.
	if (married && family % 13 === 2 && (spouse?.age ?? 0) < 45) {
		people.push({
			relationship: "child",
			sex: "male",
			age: 0,
			name: man(last),
			marital: "single",
			father: head.name,
			mother: spouse?.name ?? woman(),
		});
	}
	if (family % 7 === 3) {
		people.push({
			relationship: "parent",
			sex: "female",
			age: Math.min(OLDEST, headAge + 20 + pick(20)),
			name: woman(),
			marital: "widowed",
			...parents(),
		});
	}
	return people;
}

function schooling(age: number, pick: (below: number) => number): Education {
	if (age < 7) return "none";
	if (age < 13) return "primary_unfinished";
	if (age < 16) return "primary";
	if (age < 19) return "junior";
	const levels = ["primary", "junior", "senior", "senior", "bachelor"] as const;
	return levels[pick(levels.length)] ?? "senior";
}

/** The number of an occupation in the list. */
function work(person: Person, pick: (below: number) => number): number {
	if (person.age < 6) return 1;
	if (person.age < 19) return 3;
	if (person.relationship === "wife" && pick(2) === 0) return 2;
	// Farming, most of all.
	return [9, 9, 9, 8, 5][pick(5)] ?? 9;
}

export function demoFamilies(rts: string[], count: number): FamilyInput[] {
	let person = 0;
	return Array.from({ length: count }, (_, family): FamilyInput => {
		const rtId = rts[family % rts.length] as string;
		const pick = chooser(`family ${family}`);
		const religion: Religion = family % 10 === 6 ? "protestant" : "islam";
		let issued = "";
		const members = household(pick, family).map((one, at): MemberInput => {
			const serial = ++person;
			const born = new Date(AS_OF);
			born.setUTCFullYear(born.getUTCFullYear() - one.age);
			// Some day of the year that makes them that old.
			const birthDate = new Date(born.getTime() - pick(360) * DAY)
				.toISOString()
				.slice(0, 10);
			if (at === 0) issued = birthDate;
			const written = without.fittingNik(serial)
				? `${birthDate.slice(0, 8)}${String((Number(birthDate.slice(8)) % 28) + 1).padStart(2, "0")}`
				: birthDate;
			return {
				id: idOf(`member ${rtId} ${family} ${at}`),
				name: one.name,
				sex: one.sex,
				relationship: one.relationship,
				nik: without.nik(serial)
					? null
					: number16(NIK_REGION, written, one.sex === "female", serial),
				birth_date: birthDate,
				birth_place: BIRTH_PLACES[pick(BIRTH_PLACES.length)],
				citizenship: "wni",
				religion,
				education: schooling(one.age, pick),
				occupation: work(one, pick),
				marital_status: one.marital,
				reads: one.age < 7 ? null : "al",
				father_name: one.father,
				mother_name: one.mother,
			};
		});
		return {
			id: idOf(`family ${rtId} ${family}`),
			rt_id: rtId,
			card_number: without.cardNumber(family)
				? null
				: number16(CARD_REGION, issued, false, family + 1),
			address: `${STREETS[family % STREETS.length]} ${family + 1}`,
			members,
		};
	});
}
