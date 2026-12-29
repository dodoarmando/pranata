import { expect, it } from "@rstest/core";
import { otherLock } from "./lock-outcome";

const REFUSAL = new Error("population_locked");
const stands = (first_month: string | null) => async () => ({ first_month });

// The same month: the lock that was sent went through and its answer was lost.
it("counts a lock with the month that was sent as one's own", async () => {
	const said = otherLock("2026-12-01", REFUSAL, stands("2026-12-01"));
	await expect(said).resolves.toBeNull();
});

it("says whose month stands when somebody else locked first", async () => {
	const said = otherLock("2027-01-01", REFUSAL, stands("2026-12-01"));
	await expect(said).resolves.toBe(
		"Data awal sudah dikunci orang lain. Bulan pertama: Desember 2026.",
	);
});

it("keeps the refusal when that lock is undone by now", async () => {
	const said = otherLock("2027-01-01", REFUSAL, stands(null));
	await expect(said).rejects.toBe(REFUSAL);
});
