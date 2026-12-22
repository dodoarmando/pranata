// API-level setup for the admin specs, on Playwright's request context (Node's
// fetch cannot trust the pod's internal CA the way seed/client.ts needs).
//
// auth.setup.ts signs in once per entry of SESSIONS and saves the cookies,
// because the API allows one address a burst of 20 sign-ins and then one every
// 3 seconds. A spec starts from a saved session with
// `test.use({ storageState: sessionFile(name) })`; `page`, `context` and
// `request` are then signed in. A test whose subject is signing in, or which
// ends or loses its session, signs in a User of its own in a context made with
// `storageState: ANONYMOUS`.
//
// Every object a test creates or changes is named with a `tag()` suffix, so
// tests never share one, and neither does a retry or a repeat run on one pod.
import { randomUUID } from "node:crypto";
import { type APIRequestContext, expect, request } from "@playwright/test";
import {
	getConfirmSudoUrl,
	getGetMeUrl,
	getLoginUrl,
	getSetPasswordWithAccessLinkUrl,
} from "../../src/api/generated/auth/auth";
import { getCreateOfficialUrl } from "../../src/api/generated/government/government";
import type { CreatedUser, Permission } from "../../src/api/generated/model";
import { getCreateRoleUrl } from "../../src/api/generated/roles/roles";
import { getCreateUserUrl } from "../../src/api/generated/users/users";
import {
	ORIGIN,
	sessionFile,
	USERS_ADMIN_PASSWORD,
	USERS_ADMIN_USERNAME,
	usersAdminAccessLink,
} from "../stack";

export { sessionFile };

type Administrator = {
	username: string;
	password: string;
	accessLink: () => string;
};

// The sessions auth.setup.ts prepares. To give a spec its own Administrator,
// add it here (stack.sh creates the User and writes the link). Do not add one
// whose Access Link a test redeems itself.
export const ADMINISTRATORS = {
	access: {
		username: USERS_ADMIN_USERNAME,
		password: USERS_ADMIN_PASSWORD,
		accessLink: usersAdminAccessLink,
	},
} satisfies Record<string, Administrator>;

// A User who manages accounts without being an Administrator, shared by the
// tests of what such a User may see. auth.setup.ts creates it.
export const MANAGER = {
	username: "pengakses",
	password: "pengakses-password-123",
	displayName: "Pengelola Akses",
	permissions: ["user.manage", "role.manage", "audit.read"] as Permission[],
};

export type SessionName = keyof typeof ADMINISTRATORS | "manager";

// For a context that must not inherit the spec's saved session.
export const ANONYMOUS = { cookies: [], origins: [] };

export function tag(): string {
	return randomUUID().slice(0, 6);
}

export type Api = Awaited<ReturnType<typeof arrange>>;

// JSON calls on a signed-in request context (`page.request`, `request`, or one
// from `sessionApi`). Every call must succeed.
export async function arrange(context: APIRequestContext) {
	const me = await context.get(getGetMeUrl());
	expect(me.ok(), "the request context is signed in").toBeTruthy();
	const { csrf_token: csrf } = (await me.json()) as { csrf_token: string };

	async function send<T>(
		method: "GET" | "POST" | "PUT" | "DELETE",
		path: string,
		data?: unknown,
	): Promise<T> {
		const response = await context.fetch(path, {
			method,
			headers: { "x-csrf-token": csrf },
			data,
		});
		const text = await response.text();
		expect(
			response.ok(),
			`${method} ${path} → ${response.status()} ${text}`,
		).toBeTruthy();
		const json = response.headers()["content-type"]?.includes("json");
		return (json ? JSON.parse(text) : undefined) as T;
	}

	return {
		context,
		get: <T>(path: string) => send<T>("GET", path),
		post: <T>(path: string, data?: unknown) => send<T>("POST", path, data),
		put: <T>(path: string, data: unknown) => send<T>("PUT", path, data),
		delete: (path: string) => send<void>("DELETE", path),
		// Opens Sudo Mode for 10 minutes. A test that needs it calls this itself.
		sudo: (password: string) =>
			send<void>("POST", getConfirmSudoUrl(), { password }),
	};
}

// A request context of its own on a saved session, for a test whose page is
// somebody else. Dispose `api.context` when done.
export async function sessionApi(name: SessionName): Promise<Api> {
	return arrange(
		await request.newContext({
			baseURL: ORIGIN,
			ignoreHTTPSErrors: true,
			storageState: sessionFile(name),
		}),
	);
}

export async function signIn(
	context: APIRequestContext,
	username: string,
	password: string,
): Promise<void> {
	const response = await context.post(getLoginUrl(), {
		data: { username, password },
	});
	expect(response.ok(), `sign in ${username}`).toBeTruthy();
}

// Sets the password of the User an Access Link was issued for.
export async function redeem(
	context: APIRequestContext,
	link: string,
	password: string,
) {
	return context.post(getSetPasswordWithAccessLinkUrl(), {
		data: { token: new URL(link).hash.slice(1), password },
	});
}

export async function aRole(
	api: Api,
	name: string,
	permissions: Permission[],
): Promise<{ id: string; name: string }> {
	const { id } = await api.post<{ id: string }>(getCreateRoleUrl(), {
		name,
		permissions,
	});
	return { id, name };
}

// Needs Sudo Mode. The User has no password until `link` is redeemed.
export async function aUser(
	api: Api,
	user: {
		username: string;
		displayName: string;
		roleId: string;
		officialId?: string;
	},
): Promise<{
	id: string;
	username: string;
	displayName: string;
	link: string;
}> {
	const created = await api.post<CreatedUser>(getCreateUserUrl(), {
		username: user.username,
		display_name: user.displayName,
		role_id: user.roleId,
		official_id: user.officialId,
	});
	return {
		id: created.user.id,
		username: user.username,
		displayName: user.displayName,
		link: created.access_link.url,
	};
}

export async function anOfficial(
	api: Api,
	name: string,
): Promise<{ id: string; name: string }> {
	const { id } = await api.post<{ id: string }>(getCreateOfficialUrl(), {
		name,
	});
	return { id, name };
}
