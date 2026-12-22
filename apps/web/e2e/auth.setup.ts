// The `setup` project: saves the sessions the admin specs share. It runs on
// every run, and a pod may already have been through it: a saved session that
// still works is kept, and a used Access Link means its password is set. A User
// an earlier run created but left without a password gets a new link.
import { existsSync } from "node:fs";
import { expect, request, test as setup } from "@playwright/test";
import { getGetMeUrl } from "../src/api/generated/auth/auth";
import type { AccessLinkIssued, UserSummary } from "../src/api/generated/model";
import {
	getIssueAccessLinkUrl,
	getListUsersUrl,
} from "../src/api/generated/users/users";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	aRole,
	aUser,
	redeem,
	type SessionName,
	SHARED_USERS,
	sessionApi,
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

const administrators = Object.keys(
	ADMINISTRATORS,
) as (keyof typeof ADMINISTRATORS)[];

for (const name of administrators) {
	setup(`the ${name} Administrator's session`, async () => {
		if (await stillSignedIn(name)) return;
		const { username, password, accessLink } = ADMINISTRATORS[name];
		const context = await anonymous();
		const redeemed = await redeem(context, accessLink(), password);
		// 410: the link is used, so an earlier run set this password.
		expect([204, 410], "redeem the Access Link").toContain(redeemed.status());
		await signIn(context, username, password);
		await context.storageState({ path: sessionFile(name) });
		await context.dispose();
	});
}

// After the Administrators: the first one creates these Users.
const shared = Object.keys(SHARED_USERS) as (keyof typeof SHARED_USERS)[];

for (const name of shared) {
	setup(`the shared ${name}'s session`, async () => {
		if (await stillSignedIn(name)) return;
		const { username, password, displayName, permissions } = SHARED_USERS[name];
		const context = await anonymous();
		const admin = await sessionApi("access");
		const users = await admin.get<UserSummary[]>(getListUsersUrl());
		const found = users.find((user) => user.username === username);
		if (!found?.has_password) {
			await admin.sudo(ADMINISTRATORS.access.password);
			let link: string;
			if (found) {
				link = (
					await admin.post<AccessLinkIssued>(getIssueAccessLinkUrl(found.id))
				).url;
			} else {
				const role = await aRole(admin, displayName, permissions);
				({ link } = await aUser(admin, {
					username,
					displayName,
					roleId: role.id,
				}));
			}
			expect((await redeem(context, link, password)).status()).toBe(204);
		}
		await admin.context.dispose();
		await signIn(context, username, password);
		await context.storageState({ path: sessionFile(name) });
		await context.dispose();
	});
}
