// Fills the main e2e pod with the public site's content through the admin API:
//   bun apps/web/e2e/seed/run.ts   (after infra/dev/stack.sh up)
// then records the slugs it made in target/e2e/site-seed.json for the specs.
// `just e2e`, `just perf` and `just load` (through load/seed.sh) all run it.
import {
	copyFileSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { SeedClient } from "../../seed/client";
import { demoFamilies } from "../../seed/residents";
import {
	getAddAlbumPhotosUrl,
	getCreateAlbumUrl,
	getGetAlbumUrl,
	getUpdateAlbumPhotoUrl,
} from "../../src/api/generated/albums/albums";
import { getCreateAnnouncementUrl } from "../../src/api/generated/announcements/announcements";
import {
	getCreateApbdesVersionUrl,
	getPutApbdesRealisationUrl,
} from "../../src/api/generated/apbdes/apbdes";
import {
	getConfirmSudoUrl,
	getLogoutUrl,
} from "../../src/api/generated/auth/auth";
import {
	getCreateCategoryUrl,
	getCreateContactCategoryUrl,
} from "../../src/api/generated/categories/categories";
import { getCreateImportantContactUrl } from "../../src/api/generated/contacts/contacts";
import {
	getChangeContentSlugUrl,
	getPublishContentUrl,
} from "../../src/api/generated/content/content";
import { getCreateTransparencyDocumentUrl } from "../../src/api/generated/documents/documents";
import {
	getCancelEventUrl,
	getCreateEventUrl,
} from "../../src/api/generated/events/events";
import {
	getCreateOfficialUrl,
	getCreatePositionUrl,
	getCreateTenureUrl,
	getListPositionsUrl,
} from "../../src/api/generated/government/government";
import { getCreateIndeksDesaEditionUrl } from "../../src/api/generated/indeks-desa/indeks-desa";
import { getCreateInstitutionUrl } from "../../src/api/generated/institutions/institutions";
import { getCreateNewsPostUrl } from "../../src/api/generated/news/news";
import { getCreatePageUrl } from "../../src/api/generated/pages/pages";
import { getCreatePartnerUrl } from "../../src/api/generated/partners/partners";
import { getCreateFamilyUrl } from "../../src/api/generated/population/population";
import { getCreateQuickLinkUrl } from "../../src/api/generated/quick-links/quick-links";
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
import {
	getGetHeadsWelcomeUrl,
	getGetHomeHeroUrl,
	getPutHeadsWelcomeUrl,
	getPutHomeHeroUrl,
} from "../../src/api/generated/website/website";
import { getListPublicNewsUrl } from "../../src/api/public/client";
import {
	RESIDENT_USER,
	SEED_ADMIN_PASSWORD,
	SEED_ADMIN_USERNAME,
	type SiteSeedFile,
	seedAdminAccessLink,
} from "../stack";
import { dayFrom, doc, SEED, stampFrom, youtube } from "./site-seed";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "../../../..");
const fixtures = resolve(here, "../fixtures");
const ORIGIN = `https://localhost:${process.env.PRANATA_E2E_PORT ?? "8443"}`;
// Written last, so it also records that the seed ran to the end. `stack.sh up`
// deletes it with the pod it described.
const SEED_FILE = resolve(repoRoot, "target/e2e/site-seed.json");

type Item = { id: string; slug?: string | null; updated_at: string };

// Whether the seed's `news[0]` (published last of its News Posts) is public, asked
// without signing in.
async function firstPostPublic(): Promise<boolean> {
	const options = { tls: { rejectUnauthorized: false } } as RequestInit;
	for (let page = 1; page <= 20; page++) {
		const res = await fetch(
			`${ORIGIN}${getListPublicNewsUrl({ page: String(page) })}`,
			options,
		);
		if (!res.ok) return false;
		const body = (await res.json()) as { items: { title: string }[] };
		if (body.items.some((item) => item.title === SEED.news[0]?.title))
			return true;
		if (body.items.length === 0) return false;
	}
	return false;
}

// The pod's Village exists before any seeding, so it says nothing: the seed's
// content and its record do. Content without the record is a seed that stopped
// halfway, which a second run cannot complete.
async function alreadySeeded(): Promise<boolean> {
	if (!(await firstPostPublic())) return false;
	if (!existsSync(SEED_FILE)) {
		throw new Error(
			`seed: the pod holds part of the site seed (${SEED_FILE} is missing); run infra/dev/stack.sh up again`,
		);
	}
	return true;
}

async function main(): Promise<void> {
	if (await alreadySeeded()) {
		console.log("seed: already seeded");
		return;
	}
	const started = Date.now();
	const now = new Date();
	const api = await SeedClient.signIn({
		origin: ORIGIN,
		username: SEED_ADMIN_USERNAME,
		password: SEED_ADMIN_PASSWORD,
		accessLink: seedAdminAccessLink(),
		insecureTls: true,
	});
	const scratch = mkdtempSync(join(tmpdir(), "pranata-seed-"));
	try {
		await seed(api, now, scratch);
	} finally {
		rmSync(scratch, { recursive: true, force: true });
	}
	console.log(
		`seed: site seeded in ${((Date.now() - started) / 1000).toFixed(1)} s`,
	);
}

async function seed(
	api: SeedClient,
	now: Date,
	scratch: string,
): Promise<void> {
	// Publishes a draft and answers with its published state; `slug` is the one
	// the API derived from the title.
	const publish = async (id: string, updatedAt: string): Promise<Item> =>
		api.post<Item>(getPublishContentUrl(id), { updated_at: updatedAt });
	const create = async (path: string, body: unknown): Promise<Item> =>
		api.post<Item>(path, body);
	const createPublished = async (
		path: string,
		body: unknown,
	): Promise<Item> => {
		const draft = await create(path, body);
		return publish(draft.id, draft.updated_at);
	};
	const slugOf = (item: Item): string => {
		if (!item.slug) throw new Error(`seed: item ${item.id} has no slug`);
		return item.slug;
	};

	// Media. The upload keeps one asset per file content, so each Album photo
	// is the same picture with a different trailing byte.
	const photoPath = join(fixtures, "gps-photo.jpg");
	const photo = await api.uploadReady("image", photoPath);
	const pdf = await api.uploadReady("document", join(fixtures, "doc.pdf"));
	const albumPhotos: string[] = [];
	for (let n = 1; n <= SEED.album.photoCount; n++) {
		const copy = join(scratch, `foto-${n}.jpg`);
		copyFileSync(photoPath, copy);
		writeFileSync(
			copy,
			Buffer.concat([readFileSync(copy), Buffer.from(`\nseed-${n}`)]),
		);
		albumPhotos.push(await api.uploadReady("image", copy));
	}

	// Village Settings, with no service URL (D-04).
	const settings = await api.get<{
		hamlet_term: string;
		region_has_rw: boolean;
		tile_source: string;
		updated_at: string;
	}>(getGetVillageSettingsUrl());
	await api.put(getPutVillageSettingsUrl(), {
		hamlet_term: settings.hamlet_term,
		region_has_rw: settings.region_has_rw,
		tile_source: settings.tile_source,
		primary_colour: SEED.settings.primaryColour,
		service_url: null,
		office: SEED.settings.office,
		office_hours: SEED.settings.officeHours,
		social_links: [{ kind: "facebook", url: SEED.settings.facebook }],
		updated_at: settings.updated_at,
	});

	// Profile: vision, missions, RPJMDes period and the overview.
	const profile = await api.get<{ updated_at: string }>(
		getGetVillageProfileUrl(),
	);
	await api.put(getPutVillageProfileUrl(), {
		vision: SEED.profile.vision,
		missions: SEED.profile.missions,
		rpjmdes: SEED.profile.rpjmdes,
		overview: doc(SEED.profile.overview),
		updated_at: profile.updated_at,
	});

	// Government: the head is a built-in Position, the secretary is added.
	const positions = await api.get<{ id: string; kind: string }[]>(
		getListPositionsUrl(),
	);
	const headPosition = positions.find(
		(position) => position.kind === "village_head",
	);
	if (!headPosition) throw new Error("seed: the village has no head Position");
	const secretaryPosition = await create(getCreatePositionUrl(), {
		kind: "other",
		name: SEED.government.secretary.position,
	});
	const official = (name: string, withPhoto = false): Promise<Item> =>
		create(getCreateOfficialUrl(), {
			name,
			photo_asset_id: withPhoto ? photo : null,
		});
	const head = await official(SEED.government.head.name, true);
	const formerHead = await official(SEED.government.formerHead.name);
	const secretary = await official(SEED.government.secretary.name);
	const tenure = (
		position: string,
		who: Item,
		dates: object,
		decree: string,
		kind = "definitive",
	) =>
		create(getCreateTenureUrl(), {
			position_id: position,
			official_id: who.id,
			kind,
			decree_number: decree,
			...dates,
		});
	await tenure(
		headPosition.id,
		formerHead,
		{
			starts_on: SEED.government.formerHead.startsOn,
			ends_on: SEED.government.formerHead.endsOn,
		},
		SEED.government.formerHead.decree,
	);
	await tenure(
		headPosition.id,
		head,
		{ starts_on: SEED.government.head.startsOn },
		SEED.government.head.decree,
	);
	await tenure(
		secretaryPosition.id,
		secretary,
		{ starts_on: SEED.government.secretary.startsOn },
		SEED.government.secretary.decree,
		SEED.government.secretary.kind,
	);
	await create(getCreateInstitutionUrl(), SEED.government.institution);

	// Indeks Desa: one Edition on each scale.
	await create(getCreateIndeksDesaEditionUrl(), SEED.indeksDesa.idm);
	await create(getCreateIndeksDesaEditionUrl(), SEED.indeksDesa.indeksDesa);

	// Region: two Hamlets, listed on the region page, with an RW and its RTs in
	// the first one.
	const hamlets: Item[] = [];
	for (const name of SEED.map.hamlets)
		hamlets.push(await create(getCreateHamletUrl(), { name }));
	await seedResidents(api, (hamlets[0] as Item).id);

	// Map: Landmarks, the office point and facts, then the boundary.
	for (const landmark of SEED.map.landmarks)
		await create(getCreateLandmarkUrl(), landmark);
	const map = await api.get<{ updated_at: string }>(getGetVillageMapUrl());
	await api.put(getPutVillageMapUrl(), {
		office: SEED.map.office,
		facts: SEED.map.facts,
		updated_at: map.updated_at,
	});
	await api.put(
		getPutVillageBoundaryUrl(),
		JSON.parse(
			readFileSync(join(fixtures, "boundary-polygon.geojson"), "utf8"),
		),
	);

	// Content: the Category first, as News Posts refer to it.
	const category = await create(getCreateCategoryUrl(), {
		name: SEED.category,
	});
	const newsBody = (paragraphs: readonly string[], withVideo = false) =>
		withVideo
			? doc(
					...paragraphs.slice(0, 1),
					youtube(SEED.youtubeVideoId),
					...paragraphs.slice(1),
				)
			: doc(...paragraphs);

	// The moved post is published first, so it is the oldest; then each of the
	// eleven from the last to the first, so [0] is the newest.
	const moved = await createPublished(getCreateNewsPostUrl(), {
		title: SEED.movedNews.title,
		body: newsBody(SEED.movedNews.paragraphs),
		cover_asset_id: photo,
	});
	const movedOldSlug = slugOf(moved);
	const retitled = await api.put<Item>(getChangeContentSlugUrl(moved.id), {
		slug: SEED.movedNews.newSlug,
		updated_at: moved.updated_at,
	});
	const movedTarget = slugOf(retitled);

	const draft = await create(getCreateNewsPostUrl(), {
		title: SEED.draftNews.title,
		body: newsBody(SEED.draftNews.paragraphs),
	});
	void draft;

	const published: Item[] = [];
	for (const [index, post] of [...SEED.news.entries()].reverse()) {
		const item = await createPublished(getCreateNewsPostUrl(), {
			title: post.title,
			body: newsBody(post.paragraphs, index === 0),
			category_id: post.category ? category.id : null,
			cover_asset_id: index === 1 ? null : photo,
			cover_caption: post.coverCaption ?? null,
		});
		published[index] = item;
	}
	const newsSlugs = [...published.map(slugOf), movedTarget];

	// Announcements: one in effect, one that has ended and then moved.
	const current = await createPublished(getCreateAnnouncementUrl(), {
		title: SEED.announcements.current.title,
		body: doc(...SEED.announcements.current.paragraphs),
		starts_on: dayFrom(now, -1),
		ends_on: dayFrom(now, 30),
	});
	const ended = await createPublished(getCreateAnnouncementUrl(), {
		title: SEED.announcements.ended.title,
		body: doc(...SEED.announcements.ended.paragraphs),
		starts_on: dayFrom(now, -30),
		ends_on: dayFrom(now, -2),
	});
	await api.put(getChangeContentSlugUrl(ended.id), {
		slug: SEED.announcements.ended.newSlug,
		updated_at: ended.updated_at,
	});

	// Events: upcoming, upcoming but cancelled, and past.
	const event = (
		spec: { title: string; location: string; paragraphs: readonly string[] },
		days: number,
	) =>
		createPublished(getCreateEventUrl(), {
			title: spec.title,
			body: doc(...spec.paragraphs),
			location: spec.location,
			category_id: category.id,
			starts_at: stampFrom(now, days, "09:00"),
			ends_at: stampFrom(now, days, "12:00"),
		});
	const upcoming = await event(SEED.events.upcoming, 7);
	const cancelledEvent = await event(SEED.events.cancelled, 10);
	await api.post(getCancelEventUrl(cancelledEvent.id), {
		note: SEED.events.cancelled.note,
		updated_at: cancelledEvent.updated_at,
	});
	const past = await event(SEED.events.past, -7);

	// Pages.
	const history = await createPublished(getCreatePageUrl(), {
		title: SEED.pages.history.title,
		body: doc(...SEED.pages.history.paragraphs),
		parent_menu: "profile",
	});
	const information = await createPublished(getCreatePageUrl(), {
		title: SEED.pages.information.title,
		body: doc(...SEED.pages.information.paragraphs),
		parent_menu: "information",
	});

	// Album of three photos.
	const album = await create(getCreateAlbumUrl(), {
		title: SEED.album.title,
		description: SEED.album.description,
		held_on: dayFrom(now, -14),
	});
	await api.post(getAddAlbumPhotosUrl(album.id), {
		asset_ids: albumPhotos,
	});
	for (const [index, caption] of SEED.album.captions.entries()) {
		await api.patch(
			getUpdateAlbumPhotoUrl(album.id, albumPhotos[index] ?? ""),
			{
				caption,
			},
		);
	}
	// Captions move the Album's version, so read it again before publishing.
	const captioned = await api.get<Item>(getGetAlbumUrl(album.id));
	const publishedAlbum = await publish(album.id, captioned.updated_at);

	// Important Contacts in the Category "Darurat".
	const contactCategory = await create(getCreateContactCategoryUrl(), {
		name: SEED.contacts.category,
	});
	for (const contact of SEED.contacts.items) {
		await createPublished(getCreateImportantContactUrl(), {
			...contact,
			contact_category_id: contactCategory.id,
		});
	}

	// The APBDes document, then the APBDes figures and the Semester I realisation.
	await createPublished(getCreateTransparencyDocumentUrl(), {
		title: SEED.document.title,
		description: SEED.document.description,
		document_type: SEED.document.type,
		fiscal_year: SEED.document.fiscalYear,
		file_asset_id: pdf,
	});
	await createPublished(getCreateTransparencyDocumentUrl(), {
		title: SEED.sharedDocument.title,
		description: SEED.sharedDocument.description,
		document_type: SEED.sharedDocument.type,
		fiscal_year: SEED.sharedDocument.fiscalYear,
		file_asset_id: pdf,
	});
	await create(getCreateApbdesVersionUrl(SEED.apbdes.year), {
		adopted_on: SEED.apbdes.adoptedOn,
		amounts: SEED.apbdes.amounts,
	});
	await api.put(getPutApbdesRealisationUrl(SEED.apbdes.year, 1), {
		amounts: SEED.apbdes.realisation,
	});

	// Partners and Quick Links.
	for (const partner of SEED.partners) {
		await create(getCreatePartnerUrl(), { ...partner, logo_asset_id: photo });
	}
	for (const link of SEED.quickLinks)
		await create(getCreateQuickLinkUrl(), link);

	// Home Hero and the Head's Welcome.
	const hero = await api.get<{ updated_at: string }>(getGetHomeHeroUrl());
	await api.put(getPutHomeHeroUrl(), {
		photo_asset_id: photo,
		heading: SEED.hero.heading,
		lead: SEED.hero.lead,
		button_label: null,
		button_target: null,
		updated_at: hero.updated_at,
	});
	const welcome = await api.get<{ updated_at: string }>(
		getGetHeadsWelcomeUrl(),
	);
	await api.put(getPutHeadsWelcomeUrl(), {
		text: SEED.welcome.paragraphs.join("\n\n"),
		portrait_asset_id: photo,
		updated_at: welcome.updated_at,
	});

	const file: SiteSeedFile = {
		newsSlug: slugOf(published[0] as Item),
		newsNoCoverSlug: slugOf(published[1] as Item),
		movedNewsSlug: movedOldSlug,
		movedNewsTarget: movedTarget,
		newsSlugs,
		announcementSlug: slugOf(current),
		endedAnnouncementOldSlug: slugOf(ended),
		eventSlug: slugOf(upcoming),
		cancelledEventSlug: slugOf(cancelledEvent),
		pastEventSlug: slugOf(past),
		pageSlugs: { history: slugOf(history), information: slugOf(information) },
		albumSlug: slugOf(publishedAlbum),
		categoryId: category.id,
	};
	mkdirSync(dirname(SEED_FILE), { recursive: true });
	writeFileSync(SEED_FILE, `${JSON.stringify(file, null, "\t")}\n`);
}

// The Families (D-90) and a User who works on them.
async function seedResidents(api: SeedClient, hamletId: string): Promise<void> {
	const rw = await api.post<Item>(getCreateRegionChildUrl(hamletId), {
		number: SEED.map.rw.number,
	});
	const rts: string[] = [];
	for (const number of SEED.map.rw.rts) {
		const rt = await api.post<Item>(getCreateRegionChildUrl(rw.id), { number });
		rts.push(rt.id);
	}
	for (const family of demoFamilies(rts, SEED.families)) {
		await api.post(getCreateFamilyUrl(), family);
	}

	// Creating a Role and a User needs Sudo Mode.
	await api.post(getConfirmSudoUrl(), { password: SEED_ADMIN_PASSWORD });
	const role = await api.post<Item>(getCreateRoleUrl(), {
		name: RESIDENT_USER.role,
		permissions: RESIDENT_USER.permissions,
	});
	const { access_link: link } = await api.post<{
		access_link: { url: string };
	}>(getCreateUserUrl(), {
		username: RESIDENT_USER.username,
		display_name: RESIDENT_USER.role,
		role_id: role.id,
	});
	// Redeems the link, so that the User has a password.
	const user = await SeedClient.signIn({
		origin: ORIGIN,
		username: RESIDENT_USER.username,
		password: RESIDENT_USER.password,
		accessLink: link.url,
		insecureTls: true,
	});
	await user.post(getLogoutUrl());
}

await main();
