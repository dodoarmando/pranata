// The demo seed (D-56): fills an empty Installation with the content in
// content.ts through the admin API, the way an Administrator would.
//   PRANATA_SEED_USERNAME=... PRANATA_SEED_PASSWORD=... \
//     bun apps/web/seed/demo/run.ts --origin https://desa.example
// or `just seed demo https://desa.example`. The password and username come
// from the environment, never from argv. PRANATA_SEED_ACCESS_LINK, when set, is
// the first Administrator's Access Link, redeemed with that password first.
// PRANATA_SEED_INSECURE_TLS=1 accepts an untrusted certificate (the e2e pod's
// internal CA); never set it for a real Installation.
//
// Where the Installation holds invented residents (D-65, D-90) it adds those
// too; where it holds none, only the website; and on a real village's server
// nothing at all.
//
// Exit codes: 0 when the content is in; 3 when the Installation already has a
// Village (asked anonymously first, then as the signed-in user), before
// anything is written; 1 for anything else, naming the request
// that failed.
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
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
import { getGetMeUrl, getLogoutUrl } from "../../src/api/generated/auth/auth";
import {
	getCreateCategoryUrl,
	getCreateContactCategoryUrl,
} from "../../src/api/generated/categories/categories";
import { getCreateImportantContactUrl } from "../../src/api/generated/contacts/contacts";
import {
	getChangeContentSlugUrl,
	getPublishContentUrl,
	getSubmitContentUrl,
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
import type {
	Album,
	ContentSummary,
	HamletNode,
	HeadsWelcome,
	HomeHero,
	PositionDetail,
	Profile,
	RegionChild,
	SessionInfo,
	VillageMap,
	VillageSettings,
} from "../../src/api/generated/model";
import { getCreateNewsPostUrl } from "../../src/api/generated/news/news";
import { getCreatePageUrl } from "../../src/api/generated/pages/pages";
import { getCreatePartnerUrl } from "../../src/api/generated/partners/partners";
import { getCreateFamilyUrl } from "../../src/api/generated/population/population";
import { getCreateQuickLinkUrl } from "../../src/api/generated/quick-links/quick-links";
import {
	getCreateHamletUrl,
	getCreateRegionChildUrl,
} from "../../src/api/generated/region/region";
import { getCompleteSetupUrl } from "../../src/api/generated/setup/setup";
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
import { SeedClient } from "../client";
import { lockBaseline, recordChanges } from "../lock";
import { demoFamilies } from "../residents";
import {
	ALBUMS,
	ANNOUNCEMENTS,
	apbdes,
	CATEGORIES,
	type Category,
	CONTACTS,
	DEMO_FAMILIES,
	DRAFT_NEWS,
	dayFrom,
	doc,
	documents,
	EVENTS,
	HAMLET_HEADS,
	HAMLET_TERM,
	HERO,
	INSTITUTIONS,
	indeksDesa,
	LOGOS,
	type Logo,
	MAP,
	MOVED_NEWS,
	NEWS,
	PAGES,
	PARTNERS,
	PHOTOS,
	type Photo,
	PROFILE,
	QUICK_LINKS,
	REGION,
	rpjmdesPeriod,
	SETTINGS,
	STAFF,
	SUBMITTED_NEWS,
	stampFrom,
	VILLAGE_CODE,
	VILLAGE_HEADS,
	WELCOME,
} from "./content";
import { demoScope } from "./scope";

const EXIT_FAILED = 1;
const EXIT_HAS_VILLAGE = 3;

const here = dirname(fileURLToPath(import.meta.url));
const fixtures = resolve(here, "../../e2e/fixtures");

// Content that moves through the publishing states answers with these fields.
type Item = { id: string; slug?: string | null; updated_at: string };

class UsageError extends Error {}

function originFrom(args: string[]): string {
	const at = args.indexOf("--origin");
	const value = at === -1 ? undefined : args[at + 1];
	if (!value || args.length !== 2) {
		throw new UsageError(
			"usage: bun apps/web/seed/demo/run.ts --origin https://desa.example",
		);
	}
	let url: URL;
	try {
		url = new URL(value);
	} catch {
		throw new UsageError(`seed: ${value} is not an address`);
	}
	if (url.protocol !== "https:" && url.protocol !== "http:") {
		throw new UsageError(`seed: ${value} is not an http(s) address`);
	}
	return url.origin;
}

function fromEnv(name: string): string {
	const value = process.env[name];
	if (!value) throw new UsageError(`seed: set ${name} in the environment`);
	return value;
}

async function main(): Promise<number> {
	let origin: string;
	let username: string;
	let password: string;
	try {
		origin = originFrom(process.argv.slice(2));
		username = fromEnv("PRANATA_SEED_USERNAME");
		password = fromEnv("PRANATA_SEED_PASSWORD");
	} catch (error) {
		console.error((error as Error).message);
		return EXIT_FAILED;
	}

	const insecureTls = process.env.PRANATA_SEED_INSECURE_TLS === "1";
	const refuse = (): number => {
		console.error(
			`seed: ${origin} already has a Village; the demo seed only fills an empty Installation`,
		);
		return EXIT_HAS_VILLAGE;
	};
	let wrote = false;
	let api: SeedClient | undefined;
	try {
		// D-56: only an empty Installation. Asked first without signing in, so a
		// filled one refuses before the Access Link or a sign-in writes anything.
		if (await SeedClient.villageExists(origin, insecureTls)) return refuse();
		api = await SeedClient.signIn({
			origin,
			username,
			password,
			accessLink: process.env.PRANATA_SEED_ACCESS_LINK || undefined,
			insecureTls,
		});
		// The authoritative check, as the signed-in Administrator.
		const session = await api.get<SessionInfo>(getGetMeUrl());
		if (!session.setup_required) return refuse();
		const scope = demoScope(session);
		if (scope === "refuse") {
			// Signing in has redeemed the link by now, so say what that leaves.
			const used = process.env.PRANATA_SEED_ACCESS_LINK
				? "; the Access Link is used and the password is set, and nothing else was written"
				: "";
			console.error(
				`seed: the demo seed never writes invented residents into a real village${used}`,
			);
			return EXIT_FAILED;
		}
		wrote = true;
		const rts = await fill(api, new Date());
		if (scope === "everything") {
			await fillResidents(api, rts, password);
		} else {
			console.log(
				`seed: ${origin} holds no residents (resident data is off), so only the website is filled`,
			);
		}
		console.log(`seed: demo content added to ${origin}`);
		return 0;
	} catch (error) {
		console.error((error as Error).message);
		if (wrote) {
			console.error(
				`seed: ${origin} now holds part of the demo content; start again from a fresh database`,
			);
		}
		return EXIT_FAILED;
	} finally {
		// The session is not needed any more; a failed sign-out changes nothing.
		await api?.post(getLogoutUrl()).catch(() => undefined);
	}
}

function step(name: string): void {
	console.log(`seed: ${name}`);
}

// Answers with the ids of the RTs it made.
async function fill(api: SeedClient, now: Date): Promise<string[]> {
	const create = (path: string, body: unknown): Promise<Item> =>
		api.post<Item>(path, body);
	const publish = (item: Item): Promise<Item> =>
		api.post<Item>(getPublishContentUrl(item.id), {
			updated_at: item.updated_at,
		});
	const createPublished = async (path: string, body: unknown) =>
		publish(await create(path, body));

	// 1. The Setup Wizard: the identity comes from the dataset.
	step(`setting up the Village ${VILLAGE_CODE}`);
	await api.post(getCompleteSetupUrl(), {
		code: VILLAGE_CODE,
		hamlet_term: HAMLET_TERM,
		region_has_rw: true,
	});

	// The photos and logos go through the normal upload, so the server strips
	// their metadata (D-16).
	step("uploading photos, logos and the document");
	const photo = new Map<Photo, string>();
	for (const [key, file] of Object.entries(PHOTOS) as [Photo, string][]) {
		photo.set(key, await api.uploadReady("image", join(here, "photos", file)));
	}
	const logo = new Map<Logo, string>();
	for (const [key, file] of Object.entries(LOGOS) as [Logo, string][]) {
		logo.set(key, await api.uploadReady("image", join(here, "logos", file)));
	}
	const photoId = (key: Photo): string => photo.get(key) as string;
	const logoId = (key: Logo): string => logo.get(key) as string;
	const pdf = await api.uploadReady("document", join(fixtures, "doc.pdf"));

	// 2. Village Settings, with no service address, so D-04 stays visible.
	step("village settings");
	const settings = await api.get<VillageSettings>(getGetVillageSettingsUrl());
	await api.put(getPutVillageSettingsUrl(), {
		hamlet_term: HAMLET_TERM,
		region_has_rw: true,
		tile_source: settings.tile_source,
		logo_asset_id: logoId("desa"),
		primary_colour: SETTINGS.primaryColour,
		service_url: null,
		office: SETTINGS.office,
		office_hours: SETTINGS.officeHours,
		social_links: SETTINGS.socialLinks,
		updated_at: settings.updated_at,
	});

	// 3. Vision and Mission with the RPJMDes period, then the region tree.
	step("profile and region");
	const profile = await api.get<Profile>(getGetVillageProfileUrl());
	await api.put(getPutVillageProfileUrl(), {
		vision: PROFILE.vision,
		missions: PROFILE.missions,
		rpjmdes: rpjmdesPeriod(now),
		overview: doc(PROFILE.overview),
		updated_at: profile.updated_at,
	});
	const hamlets: HamletNode[] = [];
	const rtIds: string[] = [];
	for (const hamlet of REGION) {
		const node = await api.post<HamletNode>(getCreateHamletUrl(), {
			name: hamlet.name,
		});
		hamlets.push(node);
		for (const rw of hamlet.rws) {
			const unit = await api.post<RegionChild>(
				getCreateRegionChildUrl(node.id),
				{ number: rw.number },
			);
			for (const rt of rw.rts) {
				const { id } = await api.post<RegionChild>(
					getCreateRegionChildUrl(unit.id),
					{ number: rt },
				);
				rtIds.push(id);
			}
		}
	}

	// 4. Positions, Officials and Tenures.
	step("government");
	const positions = await api.get<PositionDetail[]>(getListPositionsUrl());
	const head = positions.find((position) => position.kind === "village_head");
	if (!head) throw new Error("seed: the Village has no village head Position");
	const holds = async (
		positionId: string,
		name: string,
		tenure: {
			kind: string;
			decree: string;
			startsOn: string;
			endsOn: string | null;
		},
	) => {
		const official = await create(getCreateOfficialUrl(), {
			name,
			photo_asset_id: null,
		});
		await create(getCreateTenureUrl(), {
			position_id: positionId,
			official_id: official.id,
			kind: tenure.kind,
			decree_number: tenure.decree,
			starts_on: tenure.startsOn,
			ends_on: tenure.endsOn,
		});
	};
	for (const tenure of VILLAGE_HEADS) await holds(head.id, tenure.name, tenure);
	for (const staff of STAFF) {
		const position = await create(getCreatePositionUrl(), {
			kind: "other",
			name: staff.position,
		});
		await holds(position.id, staff.name, {
			kind: "definitive",
			decree: staff.decree,
			startsOn: staff.startsOn,
			endsOn: null,
		});
	}
	for (const [index, hamletHead] of HAMLET_HEADS.entries()) {
		const hamlet = hamlets[index];
		if (!hamlet) throw new Error(`seed: no Hamlet for head ${hamletHead.name}`);
		const position = await create(getCreatePositionUrl(), {
			kind: "hamlet_head",
			hamlet_id: hamlet.id,
		});
		await holds(position.id, hamletHead.name, {
			kind: "definitive",
			decree: hamletHead.decree,
			startsOn: hamletHead.startsOn,
			endsOn: null,
		});
	}

	// 5. Institutions with their members.
	for (const institution of INSTITUTIONS) {
		await create(getCreateInstitutionUrl(), institution);
	}

	// 6. Indeks Desa Editions on both scales.
	step("indeks desa");
	for (const edition of indeksDesa(now)) {
		await create(getCreateIndeksDesaEditionUrl(), edition);
	}

	// 7. The map: Landmarks, the office location and facts, the boundary.
	step("map");
	for (const landmark of MAP.landmarks) {
		await create(getCreateLandmarkUrl(), landmark);
	}
	const map = await api.get<VillageMap>(getGetVillageMapUrl());
	await api.put(getPutVillageMapUrl(), {
		office: MAP.office,
		facts: MAP.facts,
		updated_at: map.updated_at,
	});
	await api.put(
		getPutVillageBoundaryUrl(),
		JSON.parse(
			readFileSync(join(fixtures, "boundary-polygon.geojson"), "utf8"),
		),
	);

	// 8. Categories, News Posts, Announcements, Events, Pages and Albums.
	step("news, announcements, events, pages and albums");
	const category = new Map<Category, string>();
	for (const [key, name] of Object.entries(CATEGORIES) as [
		Category,
		string,
	][]) {
		category.set(key, (await create(getCreateCategoryUrl(), { name })).id);
	}
	const categoryId = (key: Category | null): string | null =>
		key ? (category.get(key) ?? null) : null;

	// The moved post is published first, so it is the oldest; then the others
	// from the last to the first, so NEWS[0] is the newest.
	const moved = await createPublished(getCreateNewsPostUrl(), {
		title: MOVED_NEWS.title,
		body: doc(MOVED_NEWS.paragraphs),
		cover_asset_id: photoId(MOVED_NEWS.cover),
	});
	await api.put(getChangeContentSlugUrl(moved.id), {
		slug: MOVED_NEWS.newSlug,
		updated_at: moved.updated_at,
	});
	for (const post of [...NEWS].reverse()) {
		await createPublished(getCreateNewsPostUrl(), {
			title: post.title,
			body: doc(post.paragraphs),
			category_id: categoryId(post.category),
			cover_asset_id: post.cover ? photoId(post.cover) : null,
			cover_caption: post.coverCaption ?? null,
		});
	}
	const submitted = await create(getCreateNewsPostUrl(), {
		title: SUBMITTED_NEWS.title,
		body: doc(SUBMITTED_NEWS.paragraphs),
		category_id: categoryId("farming"),
	});
	await api.post<ContentSummary>(getSubmitContentUrl(submitted.id), {
		updated_at: submitted.updated_at,
	});
	await create(getCreateNewsPostUrl(), {
		title: DRAFT_NEWS.title,
		body: doc(DRAFT_NEWS.paragraphs),
	});

	for (const announcement of [ANNOUNCEMENTS.ended, ANNOUNCEMENTS.current]) {
		await createPublished(getCreateAnnouncementUrl(), {
			title: announcement.title,
			body: doc(announcement.paragraphs),
			starts_on: dayFrom(now, announcement.startsIn),
			ends_on: dayFrom(now, announcement.endsIn),
		});
	}

	const event = (spec: (typeof EVENTS)["upcoming"]) =>
		createPublished(getCreateEventUrl(), {
			title: spec.title,
			body: doc(spec.paragraphs),
			location: spec.location,
			category_id: categoryId(spec.category),
			starts_at: stampFrom(now, spec.inDays, spec.from),
			ends_at: stampFrom(now, spec.inDays, spec.to),
		});
	await event(EVENTS.past);
	await event(EVENTS.upcoming);
	const cancelled = await event(EVENTS.cancelled);
	await api.post(getCancelEventUrl(cancelled.id), {
		note: EVENTS.cancelled.note,
		updated_at: cancelled.updated_at,
	});

	for (const page of PAGES) {
		await createPublished(getCreatePageUrl(), {
			title: page.title,
			body: doc(page.paragraphs),
			parent_menu: page.menu,
		});
	}

	for (const spec of ALBUMS) {
		const album = await create(getCreateAlbumUrl(), {
			title: spec.title,
			description: spec.description,
			held_on: dayFrom(now, spec.heldIn),
		});
		const assets = spec.photos.map((entry) => photoId(entry.photo));
		await api.post(getAddAlbumPhotosUrl(album.id), { asset_ids: assets });
		for (const [index, entry] of spec.photos.entries()) {
			await api.patch(getUpdateAlbumPhotoUrl(album.id, assets[index] ?? ""), {
				caption: entry.caption,
			});
		}
		// Captions move the Album's version, so read it again before publishing.
		await publish(await api.get<Album>(getGetAlbumUrl(album.id)));
	}

	// 9. Contacts, documents, APBDes, Partners, Quick Links and the home page.
	step("contacts, documents, apbdes, partners and the home page");
	for (const group of CONTACTS) {
		const contactCategory = await create(getCreateContactCategoryUrl(), {
			name: group.category,
		});
		for (const contact of group.items) {
			await createPublished(getCreateImportantContactUrl(), {
				...contact,
				contact_category_id: contactCategory.id,
			});
		}
	}

	for (const document of documents(now)) {
		await createPublished(getCreateTransparencyDocumentUrl(), {
			title: document.title,
			description: document.description,
			document_type: document.type,
			fiscal_year: document.fiscalYear,
			file_asset_id: pdf,
		});
	}

	for (const year of apbdes(now)) {
		for (const version of year.versions) {
			await api.post(getCreateApbdesVersionUrl(year.year), {
				adopted_on: version.adoptedOn,
				amounts: version.amounts,
			});
		}
		for (const realisation of year.realisations) {
			await api.put(
				getPutApbdesRealisationUrl(year.year, realisation.semester),
				{ amounts: realisation.amounts },
			);
		}
	}

	for (const partner of PARTNERS) {
		await create(getCreatePartnerUrl(), {
			name: partner.name,
			url: partner.url,
			logo_asset_id: logoId(partner.logo),
		});
	}
	for (const link of QUICK_LINKS) await create(getCreateQuickLinkUrl(), link);

	const hero = await api.get<HomeHero>(getGetHomeHeroUrl());
	await api.put(getPutHomeHeroUrl(), {
		photo_asset_id: photoId(HERO.photo),
		heading: HERO.heading,
		lead: HERO.lead,
		button_label: HERO.buttonLabel,
		button_target: HERO.buttonTarget,
		updated_at: hero.updated_at,
	});
	const welcome = await api.get<HeadsWelcome>(getGetHeadsWelcomeUrl());
	await api.put(getPutHeadsWelcomeUrl(), {
		text: WELCOME.paragraphs.join("\n\n"),
		portrait_asset_id: null,
		updated_at: welcome.updated_at,
	});
	return rtIds;
}

// As a Village that uses Pranata for the first month (D-90). A Sent month
// cannot be seeded: a month has to end first.
async function fillResidents(
	api: SeedClient,
	rts: string[],
	password: string,
): Promise<void> {
	step("invented residents");
	const families = demoFamilies(rts, DEMO_FAMILIES);
	for (const family of families) await api.post(getCreateFamilyUrl(), family);
	step("the lock, events, moves and temporary stays");
	await lockBaseline(api, password);
	await recordChanges(api, families, rts, dayFrom(new Date(), 0));
}

process.exit(await main());
