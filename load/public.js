// Public-page load test (D-07): 300 concurrent visitors on the VPS budget.
// Run with `just load`, which starts the stack and a pinned k6 image.
// Visitors browse every kind of public page, search words always miss the HTML
// cache, and a publisher edits the Home Hero every 15 s, which purges the cache
// so the next visits miss too.

import { check, sleep } from "k6";
import http from "k6/http";
import { Counter } from "k6/metrics";

const BASE_URL = __ENV.BASE_URL || "https://localhost:8443";

// The phone whose image choice the visitors repeat (D-06).
const PHONE = { width: 390, density: 2, rem: 16 };
// The publisher is the e2e site seed's administrator.
const PUBLISHER = { username: "isi", password: "isi-password-123" };
const LEADS = [
	"Kabar, layanan dan data desa dalam satu tempat.",
	"Layanan desa lebih dekat, kabar desa lebih cepat.",
];
// Words that occur in the seeded content, so a search runs the real query.
const SEARCH_WORDS = [
	"musyawarah",
	"posyandu",
	"gotong",
	"pelatihan",
	"bantuan",
];

const seed = JSON.parse(open("/seed/site-seed.json"));

// Page kinds with their share of visits (percent), in a fixed order.
const PAGES = [
	["home", 26, () => "/"],
	[
		"news-list",
		10,
		() => (Math.random() < 0.5 ? "/berita" : "/berita?halaman=2"),
	],
	["news", 20, () => `/berita/${pick(seed.newsSlugs)}`],
	["album", 10, () => `/galeri/${seed.albumSlug}`],
	["search", 10, () => `/cari?q=${pick(SEARCH_WORDS)}`],
	["events", 4, () => "/agenda"],
	["profile", 4, () => "/profil"],
	["government", 4, () => "/pemerintahan"],
	["documents", 4, () => "/dokumen"],
	["contacts", 4, () => "/kontak"],
	["population", 4, () => "/penduduk"],
];

const cacheResponses = new Counter("cache_responses");
const purges = new Counter("purges");

// Never failing: they put the share of each X-Cache answer in the summary.
const pageThresholds = {};
for (const status of ["HIT", "MISS", "STALE", "BYPASS", "NONE"]) {
	pageThresholds[`cache_responses{status:${status}}`] = ["count>=0"];
}
for (const [name] of PAGES) {
	pageThresholds[`http_req_duration{page:${name},expected_response:true}`] = [
		"p(95)<1000",
	];
}

export const options = {
	insecureSkipTLSVerify: true, // Caddy's internal CA
	scenarios: {
		visitors: {
			executor: "ramping-vus",
			exec: "visit",
			startVUs: 0,
			stages: [
				{ duration: "30s", target: 300 },
				{ duration: "2m", target: 300 },
				{ duration: "15s", target: 0 },
			],
			gracefulRampDown: "10s",
		},
		publisher: {
			executor: "constant-arrival-rate",
			exec: "publish",
			rate: 1,
			timeUnit: "15s",
			duration: "170s",
			preAllocatedVUs: 1,
		},
	},
	thresholds: {
		"http_req_duration{expected_response:true}": ["p(95)<1000"],
		http_req_failed: ["rate<0.01"],
		// A failed publisher write would otherwise hide among 29 000 requests.
		"checks{page:publish}": ["rate==1"],
		purges: ["count>=10"],
		...pageThresholds,
	},
};

function pick(list) {
	return list[Math.floor(Math.random() * list.length)];
}

function pickPage() {
	let roll = Math.random() * 100;
	for (const page of PAGES) {
		roll -= page[1];
		if (roll < 0) return page;
	}
	return PAGES[0];
}

// The variant the phone would fetch for the page's first uploaded image: the
// slot is the last `sizes` entry (`vw` or `rem`), and the choice is the smallest
// `srcset` width covering it in device pixels, else the widest.
function imageUrl(html) {
	const img = html.match(/<img\b[^>]*?\ssrc="(\/media\/[^"]+)"[^>]*>/);
	if (!img) return null;
	const [tag, src] = img;
	const attribute = (name) =>
		tag.match(new RegExp(`\\s${name}="([^"]*)"`, "i"));
	const srcset = attribute("srcset");
	const sizes = attribute("sizes");
	if (!srcset || !sizes) return src;
	const slot = sizes[1].split(",").pop().trim();
	const css = slot.endsWith("vw")
		? (parseFloat(slot) / 100) * PHONE.width
		: parseFloat(slot) * PHONE.rem;
	const variants = srcset[1]
		.split(",")
		.map((entry) => entry.trim().split(" "))
		.map(([url, width]) => ({ url, width: parseInt(width, 10) }))
		.sort((a, b) => a.width - b.width);
	const fits = variants.find((v) => v.width >= css * PHONE.density);
	return (fits || variants[variants.length - 1]).url;
}

// Signs the publisher in once; every write reuses the session and CSRF token.
export function setup() {
	const login = http.post(
		`${BASE_URL}/api/auth/login`,
		JSON.stringify(PUBLISHER),
		{ headers: { "content-type": "application/json" } },
	);
	if (login.status !== 200) {
		throw new Error(
			`publisher sign-in failed (${login.status}); run load/seed.sh first`,
		);
	}
	const cookie = Object.entries(login.cookies)
		.map(([name, list]) => `${name}=${list[0].value}`)
		.join("; ");
	return { cookie, csrf: login.json().csrf_token };
}

export function visit() {
	const [name, , path] = pickPage();
	const res = http.get(`${BASE_URL}${path()}`, { tags: { page: name } });
	cacheResponses.add(1, { status: res.headers["X-Cache"] || "NONE" });
	check(res, {
		[`${name} is 200`]: (r) => r.status === 200,
		[`${name} has a heading`]: (r) => r.body.includes("<h1"),
	});
	// The browser would fetch one image variant of the page, half of the time.
	const url = imageUrl(res.body);
	if (url && Math.random() < 0.5) {
		const image = http.get(`${BASE_URL}${url}`, {
			tags: { page: "image" },
		});
		check(image, { "image is 200": (r) => r.status === 200 });
	}
	sleep(1 + Math.random() * 2);
}

// One write every 15 s: switches the Home Hero lead between two texts with the
// `updated_at` it just read, which purges the HTML cache.
export function publish(data) {
	const headers = {
		cookie: data.cookie,
		"x-csrf-token": data.csrf,
		"content-type": "application/json",
	};
	const tags = { page: "publish" };
	const read = http.get(`${BASE_URL}/api/admin/home-hero`, { headers, tags });
	const readable = check(
		read,
		{ "hero is read": (r) => r.status === 200 },
		tags,
	);
	if (!readable) return;
	const hero = read.json();
	// The lead that differs from the saved one, so every write changes
	// something and purges the cache.
	const lead = LEADS.find((l) => l !== hero.lead) ?? LEADS[0];
	const saved = http.put(
		`${BASE_URL}/api/admin/home-hero`,
		JSON.stringify({
			photo_asset_id: hero.photo ? hero.photo.id : null,
			heading: hero.heading,
			lead,
			button_label: hero.button_label,
			button_target: hero.button_target,
			updated_at: hero.updated_at,
		}),
		{ headers, tags },
	);
	if (check(saved, { "hero is saved": (r) => r.status === 200 }, tags)) {
		purges.add(1);
	}
}
