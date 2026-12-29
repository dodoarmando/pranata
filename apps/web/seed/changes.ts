// What happens to the invented Families of residents.ts in the first month
// after the lock (D-90): every kind of dated change, a voided one, and two
// Temporary Stays. Names and numbers are invented, as there.
import type {
	ArrivalInput,
	BirthInput,
	DeathInput,
	DepartureInput,
	FamilyInput,
	MemberInput,
	MoveInput,
	RegroupInput,
	StayInput,
} from "../src/api/generated/model";
import {
	getMoveFamiliesUrl,
	getRecordArrivalUrl,
	getRecordBirthUrl,
	getRecordDeathUrl,
	getRecordDepartureUrl,
	getRegroupFamiliesUrl,
} from "../src/api/generated/population/population";
import { dayFrom } from "./demo/content";
import { CARD_REGION, idOf, NIK_REGION, number16 } from "./residents";

type ChangeInput =
	| ArrivalInput
	| BirthInput
	| DeathInput
	| DepartureInput
	| MoveInput
	| RegroupInput;

export type DemoChange = {
	id: string;
	/** Where it is recorded. */
	path: string;
	/** The Families that `body` asks the `updated_at` of. */
	reads: string[];
	body: (updatedAt: (family: string) => string) => ChangeInput;
	/** Why it is voided again. */
	voided?: string;
};

/**
 * The "today" that the changes go up to: the Village's day when the server read
 * `serverNow`, kept inside `firstMonth` (its first day). The server chose that
 * month earlier, and it may be over by now.
 */
export function changeDay(serverNow: Date, firstMonth: string): string {
	const [year, month] = firstMonth.split("-").map(Number) as [number, number];
	const last = new Date(Date.UTC(year, month, 0)).toISOString().slice(0, 10);
	const today = dayFrom(serverNow, 0);
	if (today < firstMonth) return firstMonth;
	// Days as text, so no Math.min.
	if (today > last) return last;
	return today;
}

/** A day of `today`'s month, or `today` when that is still to come. */
export function dayOfMonth(today: string, day: number): string {
	const wanted = `${today.slice(0, 8)}${String(day).padStart(2, "0")}`;
	return wanted < today ? wanted : today;
}

// Serials far above those that demoFamilies counts up from 1.
const newNik = (birthDate: string, female: boolean, serial: number) =>
	number16(NIK_REGION, birthDate, female, 9000 + serial);
const newCard = (serial: number) =>
	number16(CARD_REGION, "2020-01-01", false, 9000 + serial);

function newcomer(
	serial: number,
	person: Pick<
		MemberInput,
		"name" | "sex" | "relationship" | "marital_status"
	> & { birth_date: string },
): MemberInput {
	const isChild = person.relationship === "child";
	return {
		...person,
		id: idOf(`newcomer ${serial}`),
		nik: newNik(person.birth_date, person.sex === "female", serial),
		birth_place: "Medan",
		citizenship: "wni",
		religion: "islam",
		education: isChild ? "none" : "senior",
		occupation: isChild ? 1 : 9,
		reads: isChild ? null : "al",
	};
}

/**
 * In the order to record them, with ids that do not depend on the day. Each
 * concerns one of the first six of demoFamilies, by what lives in it.
 */
export function demoChanges(
	families: FamilyInput[],
	rts: string[],
	today: string,
): DemoChange[] {
	const [young, withDaughter, moving, withGrandmother, leaving, withSons] =
		families as [
			FamilyInput,
			FamilyInput,
			FamilyInput,
			FamilyInput,
			FamilyInput,
			FamilyInput,
		];
	const change = (key: string, day: number) => {
		const id = idOf(`change ${key}`);
		return { id, header: { id, happened_on: dayOfMonth(today, day) } };
	};
	const member = (family: FamilyInput, index: number) =>
		family.members[index] as MemberInput & { id: string };
	const newFamily = (
		key: string,
		serial: number,
		members: MemberInput[],
	): FamilyInput => ({
		id: idOf(`new family ${key}`),
		updated_at: null,
		rt_id: rts[1] as string,
		card_number: newCard(serial),
		address: `Jl. Anggrek ${serial}`,
		members,
	});

	const arrival = change("arrival", 2);
	const birth = change("birth", 4);
	const death = change("death", 6);
	const move = change("move", 9);
	const departure = change("departure", 12);
	const split = change("split", 15);
	const join = change("join", 17);
	const mistake = change("mistake", 20);
	return [
		{
			id: arrival.id,
			path: getRecordArrivalUrl(),
			reads: [],
			body: (): ArrivalInput => ({
				header: arrival.header,
				from: "Medan",
				family: {
					new: newFamily("arrival", 1, [
						newcomer(1, {
							name: "Hendra Siregar",
							sex: "male",
							relationship: "head",
							marital_status: "married",
							birth_date: "1991-05-14",
						}),
						newcomer(2, {
							name: "Maya Puspita",
							sex: "female",
							relationship: "wife",
							marital_status: "married",
							birth_date: "1993-08-02",
						}),
						newcomer(3, {
							name: "Fajar Siregar",
							sex: "male",
							relationship: "child",
							marital_status: "single",
							birth_date: "2021-03-27",
						}),
					]),
				},
			}),
		},
		{
			id: birth.id,
			path: getRecordBirthUrl(),
			reads: [young.id],
			body: (updatedAt): BirthInput => ({
				header: birth.header,
				family: young.id,
				updated_at: updatedAt(young.id),
				child: {
					id: idOf("newborn"),
					name: "Indah Rahayu",
					sex: "female",
					relationship: "child",
					birth_place: "Pekanbaru",
					citizenship: "wni",
					religion: "islam",
					marital_status: "single",
					father_name: member(young, 0).name,
					mother_name: member(young, 1).name,
				},
			}),
		},
		{
			id: death.id,
			path: getRecordDeathUrl(),
			reads: [withGrandmother.id],
			body: (updatedAt): DeathInput => ({
				header: death.header,
				place: "Di rumah",
				resident: member(withGrandmother, 4).id,
				updated_at: updatedAt(withGrandmother.id),
			}),
		},
		{
			id: move.id,
			path: getMoveFamiliesUrl(),
			reads: [moving.id],
			body: (updatedAt): MoveInput => ({
				header: move.header,
				families: [{ family: moving.id, updated_at: updatedAt(moving.id) }],
				rt_id: rts.at(-1) as string,
				address: "Jl. Anggrek 7",
			}),
		},
		{
			// All of them, so that nobody lives in the Family any more.
			id: departure.id,
			path: getRecordDepartureUrl(),
			reads: [leaving.id],
			body: (updatedAt): DepartureInput => ({
				header: departure.header,
				to: "Padang",
				family: leaving.id,
				updated_at: updatedAt(leaving.id),
				residents: leaving.members.map((_, index) => member(leaving, index).id),
			}),
		},
		{
			// A grown son gets a family card of his own.
			id: split.id,
			path: getRegroupFamiliesUrl(),
			reads: [withSons.id],
			body: (updatedAt): RegroupInput => ({
				header: split.header,
				target: {
					new: {
						id: idOf("new family split"),
						rt_id: withSons.rt_id,
						card_number: newCard(2),
						address: "Jl. Anggrek 2",
					},
				},
				movers: [{ resident: member(withSons, 3).id, relationship: "head" }],
				sources: [{ family: withSons.id, updated_at: updatedAt(withSons.id) }],
			}),
		},
		{
			// A grown daughter goes to live with another Family.
			id: join.id,
			path: getRegroupFamiliesUrl(),
			reads: [withDaughter.id, withGrandmother.id],
			body: (updatedAt): RegroupInput => ({
				header: join.header,
				target: {
					existing: {
						family: withGrandmother.id,
						updated_at: updatedAt(withGrandmother.id),
					},
				},
				movers: [
					{ resident: member(withDaughter, 2).id, relationship: "relative" },
				],
				sources: [
					{ family: withDaughter.id, updated_at: updatedAt(withDaughter.id) },
				],
			}),
		},
		{
			id: mistake.id,
			path: getRecordArrivalUrl(),
			reads: [],
			body: (): ArrivalInput => ({
				header: mistake.header,
				from: "Palembang",
				family: {
					new: newFamily("mistake", 3, [
						newcomer(4, {
							name: "Yanto Maulana",
							sex: "male",
							relationship: "head",
							marital_status: "single",
							birth_date: "1988-11-30",
						}),
					]),
				},
			}),
			voided: "Tidak jadi pindah ke desa ini.",
		},
	];
}

/** One that is over and one still here. */
export function demoStays(today: string): StayInput[] {
	return [
		{
			id: idOf("stay over"),
			updated_at: null,
			name: "Dedi Kurniawan",
			sex: "male",
			identity_number: newNik("1984-02-19", false, 11),
			birth_place: "Padang",
			birth_date: "1984-02-19",
			occupation: "Pedagang",
			nationality: "wni",
			from: "Padang",
			purpose: "Menjenguk keluarga",
			host_name: "Joko Santoso",
			host_address: "Jl. Kenanga 12",
			arrived_on: dayOfMonth(today, 3),
			left_on: dayOfMonth(today, 8),
		},
		{
			id: idOf("stay here"),
			updated_at: null,
			name: "Ratna Lestari",
			sex: "female",
			identity_number: newNik("1999-10-05", true, 12),
			age: 27,
			occupation: "Mahasiswa",
			nationality: "wni",
			from: "Surakarta",
			purpose: "Kuliah kerja nyata",
			host_name: "Slamet Hidayat",
			host_address: "Jl. Melati 3",
			arrived_on: dayOfMonth(today, 10),
		},
	];
}
