import { afterEach, beforeEach, describe, expect, it } from "@rstest/core";
import { Route as robotsRoute } from "@/routes/robots[.]txt";
import { Route as rssRoute } from "@/routes/rss[.]xml";
import { Route as sitemapRoute } from "@/routes/sitemap[.]xml";

const ORIGIN = "https://desa.example";

// The GET handler of a server route, called as the server would.
function get(route: { options: object }): Promise<Response> {
	const { server } = route.options as {
		server: { handlers: { GET: () => Response | Promise<Response> } };
	};
	return Promise.resolve(server.handlers.GET());
}

const realFetch = globalThis.fetch;
const realOrigin = process.env.PRANATA_PUBLIC_ORIGIN;

beforeEach(() => {
	process.env.PRANATA_PUBLIC_ORIGIN = ORIGIN;
});

afterEach(() => {
	globalThis.fetch = realFetch;
	if (realOrigin === undefined) delete process.env.PRANATA_PUBLIC_ORIGIN;
	else process.env.PRANATA_PUBLIC_ORIGIN = realOrigin;
});

describe("rss", () => {
	it("rss has atom self link", async () => {
		globalThis.fetch = async (input) =>
			Response.json(
				String(input).includes("/news") ? { items: [] } : { name: "Contoh" },
			);
		const xml = await (await get(rssRoute)).text();
		expect(xml).toContain(
			'<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">',
		);
		expect(xml).toContain(
			`<channel>\n<title>Berita Desa Contoh</title>\n<link>${ORIGIN}</link>\n<atom:link href="${ORIGIN}/rss.xml" rel="self" type="application/rss+xml"/>`,
		);
	});
});

describe("sitemap", () => {
	// The API with no entries of its own, and the figures answering `status`.
	function figuresAnswer(status: number) {
		globalThis.fetch = async (input) => {
			if (!String(input).includes("/population")) {
				return Response.json({ entries: [] });
			}
			if (status === 200) return Response.json({});
			return Response.json({ code: "x", title: "x", status }, { status });
		};
	}
	const address = `<loc>${ORIGIN}/penduduk</loc>`;

	it("names /penduduk when there are figures", async () => {
		figuresAnswer(200);
		expect(await (await get(sitemapRoute)).text()).toContain(address);
	});

	it("leaves /penduduk out when there are none", async () => {
		figuresAnswer(404);
		const response = await get(sitemapRoute);
		expect(response.status).toBe(200);
		expect(await response.text()).not.toContain(address);
	});

	it("fails instead of leaving it out on another error", async () => {
		figuresAnswer(500);
		await expect(get(sitemapRoute)).rejects.toThrow();
	});
});

describe("robots", () => {
	it("robots needs no api", async () => {
		// No API is reachable: every request fails, and none is made.
		let calls = 0;
		globalThis.fetch = async () => {
			calls += 1;
			throw new TypeError("connection refused");
		};
		const response = await get(robotsRoute);
		expect(response.status).toBe(200);
		expect(await response.text()).toBe(
			`User-agent: *\nDisallow: /admin\nDisallow: /masuk\nDisallow: /akses\nSitemap: ${ORIGIN}/sitemap.xml\n`,
		);
		expect(calls).toBe(0);
	});
});
