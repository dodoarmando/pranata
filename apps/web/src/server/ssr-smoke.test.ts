import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { resolve } from "node:path";
import { promisify } from "node:util";
import { afterAll, beforeAll, describe, expect, it } from "@rstest/core";

const run = promisify(execFile);
const serverEntry = resolve(process.cwd(), "dist/server/index.js");

const village = {
	code: "14.01.01.2001",
	name: "Desa Contoh",
	district: "X",
	regency: "Kabupaten Pelalawan",
	province: "Riau",
	time_zone: "Asia/Jakarta",
	overview_html: "<p>Selamat datang.</p>",
	hero: null,
	vision: null,
	missions: [],
	rpjmdes: null,
	home_hero: { heading: null, lead: null, button: null, photo: null },
	settings: {
		hamlet_term: "Dusun",
		logo: null,
		office: {},
		office_hours: [],
		primary_colour: null,
		region_has_rw: true,
		service_url: null,
		social_links: [],
		tile_source: "openstreetmap",
	},
};

// Runs the real built Start handler (through our entry) in a Bun child process.
const script = (path: string) => `
const entry = (await import(${JSON.stringify(serverEntry)})).default;
const res = await entry.fetch(new Request("http://localhost${path}"));
console.log(JSON.stringify({
	status: res.status,
	csp: res.headers.get("content-security-policy"),
	html: await res.text(),
}));
`;

describe("start ssr smoke", () => {
	// The site layout loads the Village and the menu's Pages; the home page's
	// sections find nothing (404 hides a section).
	const api = createServer((req, res) => {
		requests.push(req.url ?? "");
		res.setHeader("content-type", "application/json");
		if (req.url === "/api/public/village") {
			res.end(JSON.stringify(village));
		} else if (req.url === "/api/public/pages") {
			res.end("[]");
		} else if (failNews && req.url?.startsWith("/api/public/news")) {
			res.statusCode = 500;
			res.end(JSON.stringify({ status: 500, code: "internal" }));
		} else {
			res.statusCode = 404;
			res.end(JSON.stringify({ status: 404, code: "not_found" }));
		}
	});
	let apiUrl = "";
	// Every address the pages asked the API for.
	const requests: string[] = [];
	// Set while a test needs the news API to fail; the home page reads it too.
	let failNews = false;

	beforeAll(async () => {
		if (!existsSync(serverEntry)) {
			throw new Error(
				"dist/server/index.js is missing: run `bun run build` before this test",
			);
		}
		await new Promise<void>((ok) => api.listen(0, "127.0.0.1", ok));
		apiUrl = `http://127.0.0.1:${(api.address() as AddressInfo).port}`;
	});
	afterAll(() => {
		api.close();
	});

	async function render(path: string) {
		const { stdout } = await run("bun", ["-e", script(path)], {
			env: {
				...process.env,
				PRANATA_API_INTERNAL_URL: apiUrl,
				PRANATA_PUBLIC_ORIGIN: "https://desa.example",
			},
		});
		return JSON.parse(stdout.trim().split("\n").at(-1) ?? "{}") as {
			status: number;
			csp: string;
			html: string;
		};
	}

	// The command the production container runs (Containerfile).
	const start = ["node_modules/srvx/bin/srvx.mjs", "--prod", "-s", "../client"];

	for (const [name, origin] of [
		["unset", undefined],
		["empty", ""],
	] as const) {
		it(`refuses to start with the public origin ${name}`, async () => {
			const env = {
				...process.env,
				NODE_ENV: "production",
				PORT: "0",
				PRANATA_PUBLIC_ORIGIN: origin,
			};
			if (origin === undefined) {
				delete env.PRANATA_PUBLIC_ORIGIN;
			}
			// A server that stays up is killed by the timeout: no exit code 1.
			const failure = await run("bun", [...start, "dist/server/index.js"], {
				env,
				timeout: 10_000,
			}).then(
				() => null,
				(error: { code: unknown; stderr: string }) => error,
			);
			expect(failure?.code).toBe(1);
			expect(failure?.stderr).toContain("PRANATA_PUBLIC_ORIGIN is not set");
		}, 15_000);
	}

	it("puts the response nonce on every inline script", async () => {
		const out = await render("/");
		expect(out.status).toBe(200);
		expect(out.html).toContain("Desa");
		expect(out.html).toContain("Kab. Pelalawan");
		expect(out.html).not.toContain("Kab. Kabupaten");
		const n = /'nonce-([^']+)'/.exec(out.csp)?.[1];
		expect(n).toBeTruthy();
		expect(out.html).not.toContain("__PRANATA_NONCE__");

		const scripts = [...out.html.matchAll(/<script\b([^>]*)>/g)].map(
			(m) => m[1] ?? "",
		);
		const inline = scripts.filter((attrs) => !/\bsrc=/.test(attrs));
		expect(inline.length).toBeGreaterThan(0);
		for (const attrs of inline) {
			expect(attrs).toContain(`nonce="${n}"`);
		}
		// External scripts and the csp-nonce meta carry it too.
		for (const attrs of scripts.filter((a) => /\bsrc=/.test(a))) {
			expect(attrs).toContain(`nonce="${n}"`);
		}
		expect(out.html).toContain(`<meta property="csp-nonce" content="${n}"`);
	});

	// The boundary can be megabytes of GeoJSON, and loader data is dehydrated
	// into the cached page: only the interactive map reads it, in the browser.
	it("/, /kontak and /wilayah ask for the map with boundary=false only", async () => {
		for (const path of ["/", "/kontak", "/wilayah"]) {
			requests.length = 0;
			await render(path);
			expect(
				requests.filter((url) => url.startsWith("/api/public/village/map")),
			).toEqual(["/api/public/village/map?boundary=false"]);
		}
	});

	// The layout loads but the page's own loader fails: the error shows inside
	// the layout, as the page's content.
	it("a page whose loader fails renders the error inside the layout", async () => {
		failNews = true;
		const out = await render("/berita").finally(() => {
			failNews = false;
		});
		expect(out.status).toBe(500);
		const count = (pattern: RegExp) => out.html.match(pattern)?.length ?? 0;
		expect(count(/<main\b/g)).toBe(1);
		expect(count(/id="konten"/g)).toBe(1);
		expect(count(/<header\b/g)).toBe(1);
		expect(count(/<link rel="icon"/g)).toBe(1);
		expect(out.html).toContain("Maaf, halaman ini sedang tidak dapat dimuat.");
		expect(out.html).toContain("Langsung ke konten");
		expect(out.html).toMatch(/<nav\b[^>]*aria-label="Menu utama"/);
		expect(out.html).toMatch(/<a[^>]*href="\/berita"[^>]*>Muat ulang</);
	});
});
