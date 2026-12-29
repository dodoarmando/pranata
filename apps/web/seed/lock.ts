// Locks the Baseline and records what happened since (D-90), for the demo seed
// and for `just compat`. Whatever is there already is left as it is, so a
// second run adds nothing, also on another day.
import { getConfirmSudoUrl } from "../src/api/generated/auth/auth";
import type {
	ChangeDetail,
	FamilyDetail,
	FamilyInput,
	LockCheck,
	PopulationStatus,
	Progress,
	StayDetail,
	VoidInput,
} from "../src/api/generated/model";
import {
	getCreateStayUrl,
	getGetChangeUrl,
	getGetFamilyUrl,
	getGetLockCheckUrl,
	getGetPopulationProgressUrl,
	getGetPopulationStatusUrl,
	getGetStayUrl,
	getLockBaselineUrl,
	getSetRtCheckUrl,
	getVoidChangeUrl,
} from "../src/api/generated/population/population";
import { changeDay, demoChanges, demoStays } from "./changes";
import type { SeedClient } from "./client";

/** Ticks every RT and locks, with this month as the first that is recapped. */
export async function lockBaseline(
	api: SeedClient,
	password: string,
): Promise<void> {
	const { locked } = await api.get<PopulationStatus>(
		getGetPopulationStatusUrl(),
	);
	if (locked) return;
	const { rts } = await api.get<Progress>(getGetPopulationProgressUrl());
	for (const { place, families } of rts) {
		// One where nobody lives has nothing to tick.
		if (families === 0) continue;
		await api.put(getSetRtCheckUrl(place.rt_id), { checked: true });
	}
	const { first_months } = await api.get<LockCheck>(getGetLockCheckUrl());
	await api.post(getConfirmSudoUrl(), { password });
	await api.post(getLockBaselineUrl(), { first_month: first_months[0] });
}

/**
 * Records the changes and Temporary Stays of changes.ts in the first month.
 * `families` are those of demoFamilies in `rts`. The days come from the
 * server's clock, as it refuses one that is still to come there.
 */
export async function recordChanges(
	api: SeedClient,
	families: FamilyInput[],
	rts: string[],
): Promise<void> {
	const { body, date } = await api.getWithDate<PopulationStatus>(
		getGetPopulationStatusUrl(),
	);
	if (!body.first_month) throw new Error("lock: the Baseline is not locked");
	const today = changeDay(date, body.first_month);
	for (const change of demoChanges(families, rts, today)) {
		let recorded = await api.find<ChangeDetail>(getGetChangeUrl(change.id));
		if (!recorded) {
			const read = new Map<string, string>();
			for (const id of change.reads) {
				const family = await api.get<FamilyDetail>(getGetFamilyUrl(id));
				read.set(id, family.updated_at);
			}
			recorded = await api.post<ChangeDetail>(
				change.path,
				change.body((family) => read.get(family) as string),
			);
		}
		if (change.voided && !recorded.voided) {
			const input: VoidInput = { reason: change.voided };
			await api.post(getVoidChangeUrl(change.id), input);
		}
	}
	for (const stay of demoStays(today)) {
		if (await api.find<StayDetail>(getGetStayUrl(stay.id))) continue;
		await api.post(getCreateStayUrl(), stay);
	}
}
