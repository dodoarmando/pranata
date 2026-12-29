// Locks the Baseline of the seeded e2e pod and records what happened since, for
// `just compat`: the previous release has to run on data that it cannot write.
// load/lock.sh calls it after load/seed.sh; running it twice is harmless. Never
// for `just e2e`, whose first specs still type and delete Families.

import { SeedClient } from "../../seed/client";
import { dayFrom } from "../../seed/demo/content";
import { lockBaseline, recordChanges } from "../../seed/lock";
import { demoFamilies } from "../../seed/residents";
import { getLogoutUrl } from "../../src/api/generated/auth/auth";
import type { Progress } from "../../src/api/generated/model";
import { getGetPopulationProgressUrl } from "../../src/api/generated/population/population";
import { ORIGIN, SEED_ADMIN_PASSWORD, SEED_ADMIN_USERNAME } from "../stack";
import { SEED } from "./site-seed";

const api = await SeedClient.signIn({
	origin: ORIGIN,
	username: SEED_ADMIN_USERNAME,
	password: SEED_ADMIN_PASSWORD,
	insecureTls: true,
});
const progress = await api.get<Progress>(getGetPopulationProgressUrl());
// By number, as run.ts made them.
const rts = progress.rts
	.filter(({ place }) => place.rw === SEED.map.rw.number)
	.map(({ place }) => place.rt_id);
if (rts.length !== SEED.map.rw.rts.length) {
	throw new Error(
		`lock: ${rts.length} RTs of the seed; run load/seed.sh first`,
	);
}
await lockBaseline(api, SEED_ADMIN_PASSWORD);
await recordChanges(
	api,
	demoFamilies(rts, SEED.families),
	rts,
	dayFrom(new Date(), 0),
);
await api.post(getLogoutUrl());
console.log("lock: the Baseline is locked, with changes and stays since");
