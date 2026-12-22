import { type APIRequestContext, expect } from "@playwright/test";
import type { Permission } from "../../src/api/generated/model";
import { WEBSITE_ADMIN_PASSWORD } from "../stack";
import { aRole, arrange, aUser, redeem } from "./arrange";

// Creates a Role with `permissions` and a User on it, through the admin API,
// then redeems the User's Access Link to set a password. `api` is a signed-in
// Administrator's request context (for example `page.request`); `adminPassword`
// is theirs, for the Sudo Mode the two writes need. The User is not signed in:
// the caller signs them in with the returned credentials.
export async function createContributor(
	api: APIRequestContext,
	opts: {
		username: string;
		permissions: Permission[];
		adminPassword?: string;
	},
): Promise<{ username: string; password: string }> {
	const { username, permissions } = opts;
	const password = `${username}-password-123`;
	const admin = await arrange(api);
	await admin.sudo(opts.adminPassword ?? WEBSITE_ADMIN_PASSWORD);
	const role = await aRole(admin, `Peran ${username}`, permissions);
	const user = await aUser(admin, {
		username,
		displayName: username,
		roleId: role.id,
	});
	const redeemed = await redeem(api, user.link, password);
	expect(redeemed.status(), "redeem access link").toBe(204);
	return { username, password };
}
