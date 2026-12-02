import { type APIRequestContext, expect } from "@playwright/test";
import type { Permission } from "../../src/api/generated/model";
import { WEBSITE_ADMIN_PASSWORD } from "../stack";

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
	const password = `${opts.username}-password-123`;
	const me = (await (await api.get("/api/auth/me")).json()) as {
		csrf_token: string;
	};
	const headers = { "x-csrf-token": me.csrf_token };

	const sudo = await api.post("/api/auth/sudo", {
		headers,
		data: { password: opts.adminPassword ?? WEBSITE_ADMIN_PASSWORD },
	});
	expect(sudo.ok(), "sudo").toBeTruthy();

	const role = await api.post("/api/admin/roles", {
		headers,
		data: { name: `Peran ${opts.username}`, permissions: opts.permissions },
	});
	expect(role.ok(), "create role").toBeTruthy();
	const { id: roleId } = (await role.json()) as { id: string };

	const user = await api.post("/api/admin/users", {
		headers,
		data: {
			display_name: opts.username,
			username: opts.username,
			role_id: roleId,
		},
	});
	expect(user.ok(), "create user").toBeTruthy();
	const created = (await user.json()) as { access_link: { url: string } };
	const token = new URL(created.access_link.url).hash.slice(1);

	const redeemed = await api.post("/api/auth/access-links/redeem", {
		data: { token, password },
	});
	expect(redeemed.ok(), "redeem access link").toBeTruthy();
	return { username: opts.username, password };
}
