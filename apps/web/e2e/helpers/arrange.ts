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
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { type APIRequestContext, expect, request } from "@playwright/test";
import {
	getConfirmSudoUrl,
	getGetMeUrl,
	getLoginUrl,
	getSetPasswordWithAccessLinkUrl,
} from "../../src/api/generated/auth/auth";
import {
	getCreateOfficialUrl,
	getCreatePositionUrl,
	getCreateTenureUrl,
} from "../../src/api/generated/government/government";
import {
	getDeleteIndeksDesaEditionUrl,
	getListIndeksDesaEditionsUrl,
} from "../../src/api/generated/indeks-desa/indeks-desa";
import { getCreateInstitutionUrl } from "../../src/api/generated/institutions/institutions";
import type {
	CreatedUser,
	Edition,
	Member,
	NewPosition,
	Permission,
	PositionDetail,
	Profile,
	ProfileUpdate,
	VillageMap,
	VillageSettings,
	VillageSettingsUpdate,
} from "../../src/api/generated/model";
import {
	getCreateHamletUrl,
	getCreateRegionChildUrl,
} from "../../src/api/generated/region/region";
import { getCreateRoleUrl } from "../../src/api/generated/roles/roles";
import { getCreateUserUrl } from "../../src/api/generated/users/users";
import {
	getGetVillageProfileUrl,
	getGetVillageSettingsUrl,
	getPutVillageProfileUrl,
	getPutVillageSettingsUrl,
} from "../../src/api/generated/village/village";
import {
	getCreateLandmarkUrl,
	getGetVillageMapUrl,
	getPutVillageBoundaryUrl,
	getPutVillageMapUrl,
} from "../../src/api/generated/village-map/village-map";
import { SEED } from "../seed/site-seed";
import {
	ORIGIN,
	sessionFile,
	USERS_ADMIN_PASSWORD,
	USERS_ADMIN_USERNAME,
	usersAdminAccessLink,
	VILLAGE_ADMIN_PASSWORD,
	VILLAGE_ADMIN_USERNAME,
	villageAdminAccessLink,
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
	village: {
		username: VILLAGE_ADMIN_USERNAME,
		password: VILLAGE_ADMIN_PASSWORD,
		accessLink: villageAdminAccessLink,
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

// `title` is what the screens call it: the name, or "Kepala Dusun <Hamlet>".
export async function aPosition(
	api: Api,
	position: NewPosition,
): Promise<{ id: string; title: string }> {
	const { id, title } = await api.post<PositionDetail>(
		getCreatePositionUrl(),
		position,
	);
	return { id, title };
}

// Running unless `endsOn` is given.
export async function aTenure(
	api: Api,
	tenure: {
		positionId: string;
		officialId: string;
		startsOn: string;
		endsOn?: string;
	},
): Promise<void> {
	await api.post(getCreateTenureUrl(), {
		position_id: tenure.positionId,
		official_id: tenure.officialId,
		kind: "definitive",
		starts_on: tenure.startsOn,
		ends_on: tenure.endsOn ?? null,
	});
}

export async function aHamlet(
	api: Api,
	name: string,
): Promise<{ id: string; name: string }> {
	const { id } = await api.post<{ id: string }>(getCreateHamletUrl(), { name });
	return { id, name };
}

// An RW under a Hamlet, or an RT under an RW.
export async function aRegionChild(
	api: Api,
	parentId: string,
	number: number,
): Promise<{ id: string }> {
	return api.post(getCreateRegionChildUrl(parentId), { number });
}

export async function anInstitution(
	api: Api,
	name: string,
	members: Member[] = [],
): Promise<{ id: string; name: string }> {
	const { id } = await api.post<{ id: string }>(getCreateInstitutionUrl(), {
		name,
		members,
	});
	return { id, name };
}

export async function aLandmark(api: Api, name: string): Promise<void> {
	await api.post(getCreateLandmarkUrl(), {
		name,
		category: "education",
		latitude: -0.46,
		longitude: 101.64,
	});
}

// Village Settings, the profile and the map exist once per pod: a test that
// reads or changes one first puts it in the state it needs.

// The seed's colour, Monday to Friday 08:00-15:00, no social links, "Dusun"
// over RW over RT.
export async function setVillageSettings(api: Api): Promise<void> {
	const current = await api.get<VillageSettings>(getGetVillageSettingsUrl());
	const update: VillageSettingsUpdate = {
		hamlet_term: "Dusun",
		region_has_rw: true,
		primary_colour: SEED.settings.primaryColour,
		office_hours: [1, 2, 3, 4, 5].map((day) => ({
			day,
			opens: "08:00",
			closes: "15:00",
		})),
		social_links: [],
		logo_asset_id: current.logo?.id ?? null,
		office: current.office,
		service_url: current.service_url ?? null,
		tile_source: current.tile_source,
		updated_at: current.updated_at,
	};
	await api.put(getPutVillageSettingsUrl(), update);
}

// Keeps the overview, and replaces the rest.
export async function setVillageProfile(
	api: Api,
	profile: Pick<ProfileUpdate, "vision" | "missions" | "rpjmdes">,
): Promise<void> {
	const current = await api.get<Profile>(getGetVillageProfileUrl());
	await api.put(getPutVillageProfileUrl(), {
		...profile,
		overview: current.overview ?? null,
		updated_at: current.updated_at,
	});
}

// The seed's office point and facts, with `change` over them.
export async function setVillageMap(
	api: Api,
	change: { office?: null; north?: string } = {},
): Promise<void> {
	const current = await api.get<VillageMap>(getGetVillageMapUrl());
	const { facts } = SEED.map;
	await api.put(getPutVillageMapUrl(), {
		office: change.office === null ? null : SEED.map.office,
		facts: {
			...facts,
			borders: {
				...facts.borders,
				north: change.north ?? facts.borders.north,
			},
		},
		updated_at: current.updated_at,
	});
}

export async function setBoundary(api: Api): Promise<void> {
	const file = resolve(
		import.meta.dirname,
		"../fixtures/boundary-polygon.geojson",
	);
	await api.put(
		getPutVillageBoundaryUrl(),
		JSON.parse(readFileSync(file, "utf8")),
	);
}

// Editions are unique by year: a test that records one clears its year first
// and afterwards, so the public site keeps the seed's two.
export async function removeEditions(api: Api, years: number[]): Promise<void> {
	const editions = await api.get<Edition[]>(getListIndeksDesaEditionsUrl());
	for (const edition of editions) {
		if (years.includes(edition.year))
			await api.delete(getDeleteIndeksDesaEditionUrl(edition.id));
	}
}
