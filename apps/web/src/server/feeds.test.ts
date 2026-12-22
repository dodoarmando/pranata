import { afterEach, beforeEach, describe, expect, it } from "@rstest/core";
import { Route as rssRoute } from "@/routes/rss[.]xml";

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
