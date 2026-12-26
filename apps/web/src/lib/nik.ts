// What a NIK says about its holder (D-72), as `numbers.rs` of the API reads
// it: digits 7 to 12 are the birth date, the day raised by 40 for a woman.

import { isoDate } from "./typed-date";

const FEMALE_DAY = 40;

export interface NikFacts {
	birthDate: string;
	sex: "male" | "female";
}

// `null` unless the NIK is 16 digits with a real date in it. The year has two
// digits: it is read as this century unless that date lies after `today`
// ("YYYY-MM-DD"), so the answer is a suggestion for someone past 100.
export function readNik(nik: string, today: string): NikFacts | null {
	if (!/^\d{16}$/.test(nik)) return null;
	const raw = Number(nik.slice(6, 8));
	const female = raw > FEMALE_DAY;
	const day = female ? raw - FEMALE_DAY : raw;
	const month = Number(nik.slice(8, 10));
	const year = Number(nik.slice(10, 12));
	const recent = isoDate(2000 + year, month, day);
	// 2000 has every date that 1900 has, so a failure here is final.
	if (!recent) return null;
	const birthDate = recent <= today ? recent : isoDate(1900 + year, month, day);
	return birthDate ? { birthDate, sex: female ? "female" : "male" } : null;
}

// Which of the typed facts a complete NIK contradicts, as `mismatch` in
// `numbers.rs` compares them: the year only by its last two digits, since a
// NIK cannot tell the century. `readNik` guesses one, and would warn about
// everyone past 100.
export function nikMismatch(
	nik: string,
	birthDate: string | null,
	sex: string | null,
): { birthDate: boolean; sex: boolean } {
	if (!/^\d{16}$/.test(nik)) return { birthDate: false, sex: false };
	const raw = Number(nik.slice(6, 8));
	const female = raw > FEMALE_DAY;
	const day = String(female ? raw - FEMALE_DAY : raw).padStart(2, "0");
	const digits = `${nik.slice(10, 12)}-${nik.slice(8, 10)}-${day}`;
	return {
		birthDate: Boolean(birthDate) && birthDate?.slice(2) !== digits,
		sex: Boolean(sex) && sex !== (female ? "female" : "male"),
	};
}
