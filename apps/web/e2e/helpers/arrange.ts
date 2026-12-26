// API-level setup for the admin specs, on Playwright's request context (Node's
// fetch cannot trust the pod's internal CA the way seed/client.ts needs).
//
// auth.setup.ts signs in once per entry of ADMINISTRATORS and SHARED_USERS and
// saves the cookies, because the API allows one address a burst of 20 sign-ins
// and then one every 3 seconds. A spec starts from a saved session with
// `test.use({ storageState: sessionFile(name) })`; `page`, `context` and
// `request` are then signed in. A test whose subject is signing in, or which
// ends the session on the server, signs in a User of its own in a context made
// with `storageState: ANONYMOUS`.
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
	getPublishContentUrl,
	getSubmitContentUrl,
} from "../../src/api/generated/content/content";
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
import {
	getGetMediaUrl,
	getUploadMediaUrl,
} from "../../src/api/generated/media/media";
import type {
	CreatedUser,
	Edition,
	FamilyDetail,
	FamilyInput,
	FamilyRow,
	HomeHero,
	HomeHeroUpdate,
	LookupResult,
	MediaAsset,
	Member,
	MemberInput,
	NewPosition,
	NewsPost,
	Permission,
	PositionDetail,
	Profile,
	ProfileUpdate,
	RegionTree,
	VillageMap,
	VillageSettings,
	VillageSettingsUpdate,
} from "../../src/api/generated/model";
import { getCreateNewsPostUrl } from "../../src/api/generated/news/news";
import {
	getCreateFamilyUrl,
	getDeleteFamilyUrl,
	getGetFamilyUrl,
	getListRtFamiliesUrl,
	getLookupResidentsUrl,
} from "../../src/api/generated/population/population";
import {
	getCreateHamletUrl,
	getCreateRegionChildUrl,
	getGetRegionTreeUrl,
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
import {
	getGetHomeHeroUrl,
	getPutHomeHeroUrl,
} from "../../src/api/generated/website/website";
import { doc, SEED } from "../seed/site-seed";
import {
	ADMIN_PASSWORD,
	ADMIN_USERNAME,
	accessLink,
	ORIGIN,
	sessionFile,
	USERS_ADMIN_PASSWORD,
	USERS_ADMIN_USERNAME,
	usersAdminAccessLink,
	VILLAGE_ADMIN_PASSWORD,
	VILLAGE_ADMIN_USERNAME,
	villageAdminAccessLink,
	WEBSITE_ADMIN_PASSWORD,
	WEBSITE_ADMIN_USERNAME,
	WEBSITE_ADMIN2_PASSWORD,
	WEBSITE_ADMIN2_USERNAME,
	websiteAdmin2AccessLink,
	websiteAdminAccessLink,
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
	content: {
		username: WEBSITE_ADMIN_USERNAME,
		password: WEBSITE_ADMIN_PASSWORD,
		accessLink: websiteAdminAccessLink,
	},
	website: {
		username: WEBSITE_ADMIN2_USERNAME,
		password: WEBSITE_ADMIN2_PASSWORD,
		accessLink: websiteAdmin2AccessLink,
	},
	profile: {
		username: ADMIN_USERNAME,
		password: ADMIN_PASSWORD,
		accessLink,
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

// A User who writes content but cannot publish it, shared likewise.
export const WRITER = {
	username: "penulis",
	password: "penulis-password-123",
	displayName: "Penulis Konten",
	permissions: ["content.write"] as Permission[],
};

// The sessions of Users who are not Administrators.
export const SHARED_USERS = { manager: MANAGER, writer: WRITER };

export type SessionName =
	| keyof typeof ADMINISTRATORS
	| keyof typeof SHARED_USERS;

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
		method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE",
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
		patch: <T>(path: string, data: unknown) => send<T>("PATCH", path, data),
		delete: (path: string, data?: unknown) => send<void>("DELETE", path, data),
		upload: async (
			kind: "image" | "document",
			file: { name: string; mimeType: string; buffer: Buffer },
		): Promise<MediaAsset> => {
			const response = await context.post(getUploadMediaUrl(), {
				headers: { "x-csrf-token": csrf },
				multipart: { kind, file },
			});
			expect(response.ok(), `upload ${file.name}`).toBeTruthy();
			return response.json();
		},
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

// A User of the test's own, on a Role of its own. Needs an Administrator's
// password, for Sudo Mode. The User has no password until `link` is redeemed.
export async function aLinkedUser(
	admin: Api,
	adminPassword: string,
	permissions: Permission[],
) {
	await admin.sudo(adminPassword);
	const name = `uji-${tag()}`;
	const role = await aRole(admin, `Peran ${name}`, permissions);
	return aUser(admin, { username: name, displayName: name, roleId: role.id });
}

// The same, with a password set and signed in on `context`. Returns the
// password.
export async function aSignedInUser(
	context: APIRequestContext,
	admin: Api,
	adminPassword: string,
	permissions: Permission[],
): Promise<string> {
	const user = await aLinkedUser(admin, adminPassword, permissions);
	const password = `${user.username}-password-123`;
	expect((await redeem(context, user.link, password)).status()).toBe(204);
	await signIn(context, user.username, password);
	return password;
}

// The API keeps one asset per file content, so the same bytes give the same
// asset. Answers once its variants are processed.
export async function anAsset(
	api: Api,
	kind: "image" | "document",
	file: { name: string; mimeType: string; buffer: Buffer },
): Promise<MediaAsset> {
	const { id } = await api.upload(kind, file);
	let asset: MediaAsset | undefined;
	await expect
		.poll(
			async () => {
				asset = await api.get<MediaAsset>(getGetMediaUrl(id));
				return asset.status;
			},
			{ timeout: 45_000 },
		)
		.toBe("ready");
	return asset as MediaAsset;
}

// A Draft News Post by the signed-in User.
export async function aNewsPost(
	api: Api,
	title: string,
	options: { categoryId?: string; coverId?: string; caption?: string } = {},
): Promise<NewsPost> {
	return api.post(getCreateNewsPostUrl(), {
		title,
		body: doc(`Isi ${title}.`),
		category_id: options.categoryId ?? null,
		cover_asset_id: options.coverId ?? null,
		cover_caption: options.caption ?? null,
	});
}

type Versioned = { id: string; updated_at: string };

export async function submit<T extends Versioned>(
	api: Api,
	item: Versioned,
): Promise<T> {
	return api.post(getSubmitContentUrl(item.id), {
		updated_at: item.updated_at,
	});
}

export async function publish<T extends Versioned & { slug?: string | null }>(
	api: Api,
	item: Versioned,
): Promise<T> {
	return api.post(getPublishContentUrl(item.id), {
		updated_at: item.updated_at,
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

// An RT of the test's own: RT 003 of an RW nobody else has. `label` is what the
// screens call it.
export async function anRt(
	api: Api,
): Promise<{ id: string; label: string; hamlet: string }> {
	const hamlet = await aHamlet(api, `Kenari ${tag()}`);
	const tree = await api.get<RegionTree>(getGetRegionTreeUrl());
	const taken = tree.hamlets.flatMap(({ rws }) => rws.map((rw) => rw.number));
	const number = Math.max(200, ...taken.filter((n) => n > 200)) + 1;
	const rw = await aRegionChild(api, hamlet.id, number);
	const { id } = await aRegionChild(api, rw.id, 3);
	return { id, label: `RT 003 RW ${number}`, hamlet: hamlet.name };
}

// The places that the files of tools/import-fixtures name: RW 1 with RT 1 to 3
// in Hamlet Mawar, and RW 2 with RT 1 in Hamlet Melati. RWs are numbered across
// the Village, so every run on a pod shares them, without the Families an
// earlier one left there. Answers with the ids of the four RTs.
export async function theImportedRts(api: Api): Promise<string[]> {
	const ids: string[] = [];
	for (const [name, rwNumber, rtNumbers] of [
		["Mawar", 1, [1, 2, 3]],
		["Melati", 2, [1]],
	] as const) {
		const { hamlets } = await api.get<RegionTree>(getGetRegionTreeUrl());
		const known = hamlets
			.flatMap(({ rws }) => rws)
			.find(({ number }) => number === rwNumber);
		const hamlet =
			hamlets.find((one) => one.name === name) ?? (await aHamlet(api, name));
		const rw = known ?? (await aRegionChild(api, hamlet.id, rwNumber));
		for (const number of rtNumbers) {
			const rt = known?.rts.find((one) => one.number === number);
			ids.push((rt ?? (await aRegionChild(api, rw.id, number))).id);
		}
	}
	for (const id of ids) {
		const families = await api.get<FamilyRow[]>(getListRtFamiliesUrl(id));
		for (const family of families) {
			await removeFamily(api, family.id);
		}
	}
	return ids;
}

// 16 digits nobody else has. With a birth day ("120380") it is a NIK of that
// day; every number a test makes up starts with 99, which no province has.
export function aNumber(day = "010120"): string {
	const serial = Math.floor(Math.random() * 10_000);
	const region = Math.floor(Math.random() * 10_000);
	return `99${String(region).padStart(4, "0")}${day}${String(serial).padStart(4, "0")}`;
}

// A Family whose members are nothing but what is given.
export async function aFamily(
	api: Api,
	rtId: string,
	members: (Pick<MemberInput, "name" | "sex" | "relationship"> &
		Partial<MemberInput>)[],
	card: Pick<FamilyInput, "address" | "card_number"> = {},
): Promise<FamilyDetail> {
	return api.post(getCreateFamilyUrl(), {
		id: randomUUID(),
		updated_at: null,
		rt_id: rtId,
		members,
		...card,
	});
}

export async function removeFamily(api: Api, id: string): Promise<void> {
	const { updated_at } = await api.get<FamilyDetail>(getGetFamilyUrl(id));
	await api.delete(getDeleteFamilyUrl(id), { updated_at });
}

// Deletes the Families that hold one of these numbers, so that a test which
// types fixed ones can run again.
export async function freeNumbers(api: Api, numbers: string[]): Promise<void> {
	for (const number of numbers) {
		const { matches } = await api.post<LookupResult>(getLookupResidentsUrl(), {
			card_number: number,
			nik: number,
		});
		for (const { family } of matches) {
			await removeFamily(api, family.id);
		}
	}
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

// The seed's heading and lead, no button and no photo, with `change` over them.
export async function setHero(
	api: Api,
	change: Partial<Omit<HomeHeroUpdate, "updated_at">> = {},
): Promise<void> {
	const current = await api.get<HomeHero>(getGetHomeHeroUrl());
	await api.put(getPutHomeHeroUrl(), {
		heading: SEED.hero.heading,
		lead: SEED.hero.lead,
		button_label: null,
		button_target: null,
		photo_asset_id: null,
		...change,
		updated_at: current.updated_at,
	});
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
