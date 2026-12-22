// The `setup` project: saves the sessions the admin specs share. It runs on
// every run, and a pod may already have been through it: a saved session that
// still works is kept, and a used Access Link means its password is set.
import { existsSync } from "node:fs";
import { expect, request, test as setup } from "@playwright/test";
import { getGetMeUrl } from "../src/api/generated/auth/auth";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	redeem,
	type SessionName,
	sessionFile,
	signIn,
} from "./helpers/arrange";
import { ORIGIN } from "./stack";

function anonymous() {
	return request.newContext({
		baseURL: ORIGIN,
		ignoreHTTPSErrors: true,
		storageState: ANONYMOUS,
	});
}

// Asks the API, as the cookies of an earlier pod are worth nothing.
async function stillSignedIn(name: SessionName): Promise<boolean> {
	if (!existsSync(sessionFile(name))) return false;
	const context = await request.newContext({
		baseURL: ORIGIN,
		ignoreHTTPSErrors: true,
		storageState: sessionFile(name),
	});
	const me = await context.get(getGetMeUrl());
	await context.dispose();
	return me.ok();
}

for (const [name, administrator] of Object.entries(ADMINISTRATORS)) {
	setup(`the ${name} Administrator's session`, async () => {
		if (await stillSignedIn(name)) return;
		const { username, password, accessLink } = administrator;
		const context = await anonymous();
		const redeemed = await redeem(context, accessLink(), password);
		// 410: the link is used, so an earlier run set this password.
		expect([204, 410], "redeem the Access Link").toContain(redeemed.status());
		await signIn(context, username, password);
		await context.storageState({ path: sessionFile(name) });
		await context.dispose();
	});
}
