import { describe, expect, it } from "@rstest/core";
import { NONCE_PLACEHOLDER } from "@/lib/nonce";
import { createAdminShell } from "./admin-shell";
import { createHandler } from "./handler";
import { createHtmlCache } from "./html-cache";

const TOKEN = "s3cret-purge-token";
const adminShell = createAdminShell(
	`<script defer src="/admin-app/js/index.js" nonce="${NONCE_PLACEHOLDER}"></script>`,
);

function setup(render?: (req: Request) => Response) {
	let renders = 0;
	const cache = createHtmlCache({ max: 10, ttlMs: 60_000 });
	const handler = createHandler({
		cache,
		purgeToken: TOKEN,
		adminShell,
		render: async (req) => {
			renders += 1;
			return (
				render?.(req) ??
				new Response(`<script nonce="${NONCE_PLACEHOLDER}">1</script>`, {
					headers: { "content-type": "text/html; charset=utf-8" },
				})
			);
		},
	});
	return { handler, cache, renders: () => renders };
}

const get = (path: string, headers?: Record<string, string>) =>
	new Request(`http://localhost${path}`, { headers });

describe("server handler", () => {
	it("serves MISS then HIT with a fresh nonce each time", async () => {
		const { handler, renders } = setup();
		const first = await handler(get("/?halaman=1"));
		const second = await handler(get("/?halaman=1"));
		expect(first.headers.get("x-cache")).toBe("MISS");
		expect(second.headers.get("x-cache")).toBe("HIT");
		expect(renders()).toBe(1);
		const n1 = /nonce-([^']+)'/.exec(
			first.headers.get("content-security-policy") ?? "",
		)?.[1];
		const n2 = /nonce-([^']+)'/.exec(
			second.headers.get("content-security-policy") ?? "",
		)?.[1];
		expect(n1).not.toBe(n2);
		expect(await first.text()).toContain(`nonce="${n1}"`);
		expect(await second.text()).toContain(`nonce="${n2}"`);
	});

	it("keys on path and the parameters pages read", async () => {
		const { handler, renders } = setup();
		await handler(get("/?halaman=1"));
		await handler(get("/?halaman=2"));
		await handler(get("/berita"));
		expect(renders()).toBe(3);
	});

	it("tracking parameters share the canonical key", async () => {
		const { handler, renders } = setup();
		await handler(get("/berita"));
		const shared = await handler(get("/berita?utm_source=wa"));
		const fbclid = await handler(get("/berita?fbclid=abc&utm_medium=x"));
		expect(shared.headers.get("x-cache")).toBe("HIT");
		expect(fbclid.headers.get("x-cache")).toBe("HIT");
		expect(renders()).toBe(1);
	});

	it("a malformed page parameter bypasses the cache", async () => {
		const { handler, cache, renders } = setup();
		for (const n of [1, 2]) {
			const res = await handler(get(`/berita?halaman=${n}0000`));
			expect(res.headers.get("x-cache")).toBe("BYPASS");
		}
		expect(renders()).toBe(2);
		expect(cache.size()).toBe(0);
	});

	it("search bypasses the cache", async () => {
		const { handler, cache, renders } = setup();
		await handler(get("/cari?q=desa"));
		const again = await handler(get("/cari?q=desa"));
		expect(again.headers.get("x-cache")).toBe("BYPASS");
		expect(renders()).toBe(2);
		expect(cache.size()).toBe(0);
	});

	it("admin path skips the cache", async () => {
		const { handler, cache, renders } = setup();
		const nonces = new Set<string>();
		for (const _ of [1, 2]) {
			const res = await handler(get("/admin/situs"));
			expect(res.status).toBe(200);
			expect(res.headers.get("cache-control")).toBe("no-store");
			expect(res.headers.has("x-cache")).toBe(false);
			const n = /nonce-([^']+)'/.exec(
				res.headers.get("content-security-policy") ?? "",
			)?.[1];
			expect(await res.text()).toContain(`nonce="${n}"`);
			nonces.add(n ?? "");
		}
		expect(nonces.size).toBe(2);
		expect(renders()).toBe(0);
		expect(cache.size()).toBe(0);
	});

	it("bypasses private paths the admin shell does not answer, sessions and non-GET", async () => {
		const { handler, cache } = setup();
		for (const path of ["/Admin", "/masuk/x", "/akses/abc"]) {
			const res = await handler(get(path));
			expect(res.headers.get("x-cache")).toBe("BYPASS");
			expect(res.headers.get("content-security-policy")).toContain(
				"frame-ancestors 'none'",
			);
			expect(await res.text()).not.toContain(NONCE_PLACEHOLDER);
		}
		const withSession = await handler(
			get("/", { cookie: "a=b; pranata_session=xyz" }),
		);
		expect(withSession.headers.get("x-cache")).toBe("BYPASS");
		const post = await handler(
			new Request("http://localhost/", { method: "POST" }),
		);
		expect(post.headers.get("x-cache")).toBe("BYPASS");
		expect(cache.size()).toBe(0);
	});

	it("does not cache non-200 responses", async () => {
		const { handler, cache } = setup(
			() =>
				new Response("Situs desa belum disiapkan.", {
					status: 503,
					headers: { "content-type": "text/html" },
				}),
		);
		const res = await handler(get("/"));
		expect(res.status).toBe(503);
		expect(res.headers.get("x-cache")).toBe("MISS");
		expect(cache.size()).toBe(0);
	});

	it("purges with a valid token and hides the route otherwise", async () => {
		const { handler, cache } = setup();
		await handler(get("/"));
		expect(cache.size()).toBe(1);
		const purge = (headers?: Record<string, string>, method = "POST") =>
			handler(
				new Request("http://localhost/_internal/cache/purge", {
					method,
					headers,
				}),
			);
		expect((await purge({ "x-pranata-purge-token": "wrong" })).status).toBe(
			404,
		);
		expect((await purge()).status).toBe(404);
		expect(
			(await purge({ "x-pranata-purge-token": TOKEN }, "GET")).status,
		).toBe(404);
		expect(cache.size()).toBe(1);
		expect((await purge({ "x-pranata-purge-token": TOKEN })).status).toBe(204);
		expect(cache.size()).toBe(0);
	});

	it("rejects every purge when no token is configured", async () => {
		const handler = createHandler({
			cache: createHtmlCache({}),
			purgeToken: "",
			adminShell,
			render: async () => new Response("x"),
		});
		const res = await handler(
			new Request("http://localhost/_internal/cache/purge", {
				method: "POST",
				headers: { "x-pranata-purge-token": "" },
			}),
		);
		expect(res.status).toBe(404);
	});

	it("bypasses case and encoding variants of private paths", async () => {
		const { handler, cache, renders } = setup();
		const paths = [
			"/Admin",
			"/ADMIN/users",
			"/MASUK",
			"/%61dmin",
			"/%41dmin/x",
			"/akses%2Fabc",
			"/AKSES",
			"//admin",
			"/admin//x",
			"/./admin",
			"/%5Finternal/x",
		];
		for (const path of paths) {
			const res = await handler(get(path));
			expect(res.headers.get("x-cache") ?? "404").not.toMatch(/HIT|MISS/);
		}
		expect(cache.size()).toBe(0);
		expect(renders()).toBeGreaterThan(0);
	});

	it("bypasses malformed percent-encoding", async () => {
		const { handler, cache } = setup();
		const res = await handler(get("/%E0%A4%A"));
		expect(res.headers.get("x-cache")).toBe("BYPASS");
		expect(cache.size()).toBe(0);
	});

	it("still caches ordinary paths that merely start with the letters", async () => {
		const { handler, cache } = setup();
		await handler(get("/administrasi"));
		expect(cache.size()).toBe(1);
	});

	it("does not cache responses that set cookies or are private", async () => {
		const variants: Record<string, string>[] = [
			{ "set-cookie": "a=b" },
			{ "cache-control": "private, max-age=0" },
			{ "cache-control": "no-store" },
			{ "cache-control": "No-Cache" },
		];
		for (const headers of variants) {
			const { handler, cache } = setup(
				() =>
					new Response("<p>x</p>", {
						headers: { "content-type": "text/html", ...headers },
					}),
			);
			const res = await handler(get("/"));
			expect(res.headers.get("x-cache")).toBe("MISS");
			expect(cache.size()).toBe(0);
		}
	});

	it("drops a render that started before a purge", async () => {
		let release: () => void = () => {};
		const gate = new Promise<void>((resolve) => {
			release = resolve;
		});
		const cache = createHtmlCache({});
		const handler = createHandler({
			cache,
			purgeToken: TOKEN,
			adminShell,
			render: async () => {
				await gate;
				return new Response("<p>old</p>", {
					headers: { "content-type": "text/html" },
				});
			},
		});
		const pending = handler(get("/"));
		await handler(
			new Request("http://localhost/_internal/cache/purge", {
				method: "POST",
				headers: { "x-pranata-purge-token": TOKEN },
			}),
		);
		release();
		await pending;
		expect(cache.size()).toBe(0);
	});

	it("shares one render between concurrent misses", async () => {
		let renders = 0;
		const handler = createHandler({
			cache: createHtmlCache({}),
			purgeToken: TOKEN,
			adminShell,
			render: async () => {
				renders += 1;
				await new Promise((r) => setTimeout(r, 20));
				return new Response(`<script nonce="${NONCE_PLACEHOLDER}"></script>`, {
					headers: { "content-type": "text/html" },
				});
			},
		});
		const responses = await Promise.all(
			Array.from({ length: 25 }, () => handler(get("/"))),
		);
		expect(renders).toBe(1);
		const nonces = new Set(
			await Promise.all(
				responses.map(async (r) => /nonce="([^"]+)"/.exec(await r.text())?.[1]),
			),
		);
		expect(nonces.size).toBe(25);
	});

	it("does not share an uncacheable render between visitors", async () => {
		let renders = 0;
		const handler = createHandler({
			cache: createHtmlCache({}),
			purgeToken: TOKEN,
			adminShell,
			render: async () => {
				renders += 1;
				await new Promise((r) => setTimeout(r, 10));
				return new Response("<p>x</p>", {
					headers: { "content-type": "text/html", "set-cookie": "a=b" },
				});
			},
		});
		await Promise.all([
			handler(get("/")),
			handler(get("/")),
			handler(get("/")),
		]);
		expect(renders).toBe(3);
	});

	describe("head uses the cache", () => {
		const head = (path: string, headers?: Record<string, string>) =>
			new Request(`http://localhost${path}`, { method: "HEAD", headers });
		const page = () =>
			new Response(`<script nonce="${NONCE_PLACEHOLDER}">1</script>`, {
				headers: {
					"content-type": "text/html",
					link: "</a.css>; rel=preload",
					"cache-control": "public, max-age=60",
				},
			});
		// Everything but what differs between any two answers: the nonce.
		const headersOf = (res: Response) =>
			[...res.headers]
				.filter(([name]) => name !== "content-security-policy")
				.sort();

		it("renders what a GET would on a miss and stores it", async () => {
			const methods: string[] = [];
			const { handler } = setup((req) => {
				methods.push(req.method);
				return page();
			});
			const miss = await handler(head("/berita?utm_source=wa"));
			expect(miss.status).toBe(200);
			expect(miss.headers.get("x-cache")).toBe("MISS");
			expect(miss.body).toBeNull();
			const got = await handler(get("/berita"));
			expect(got.headers.get("x-cache")).toBe("HIT");
			expect(methods).toEqual(["GET"]);
		});

		it("answers a hit with the GET's headers and no body", async () => {
			const { handler, renders } = setup(page);
			await handler(get("/berita"));
			const got = await handler(get("/berita"));
			const headed = await handler(head("/berita"));
			expect(headed.status).toBe(got.status);
			expect(headed.body).toBeNull();
			const length = (await got.arrayBuffer()).byteLength;
			expect(headed.headers.get("content-length")).toBe(String(length));
			headed.headers.delete("content-length");
			expect(headersOf(headed)).toEqual(headersOf(got));
			expect(headed.headers.get("content-security-policy")).toContain("nonce-");
			expect(renders()).toBe(1);
		});

		it("shares one render with a GET, whichever comes first", async () => {
			for (const order of [
				[head, get],
				[get, head],
			]) {
				const { handler, renders } = setup(page);
				const answers = await Promise.all(
					order.map((request) => handler(request("/berita"))),
				);
				expect(renders()).toBe(1);
				expect(answers.map((r) => r.headers.get("x-cache"))).toEqual([
					"MISS",
					"MISS",
				]);
			}
		});

		it("drops a render that started before a purge", async () => {
			const { handler, cache } = setup(page);
			const pending = handler(head("/"));
			await handler(
				new Request("http://localhost/_internal/cache/purge", {
					method: "POST",
					headers: { "x-pranata-purge-token": TOKEN },
				}),
			);
			await pending;
			expect(cache.size()).toBe(0);
		});

		it("bypasses the cache where a GET would", async () => {
			const methods: string[] = [];
			const { handler, cache } = setup((req) => {
				methods.push(req.method);
				return page();
			});
			const requests = [
				head("/cari?q=desa"),
				head("/masuk/x"),
				head("/", { cookie: "pranata_session=xyz" }),
			];
			for (const request of requests) {
				const res = await handler(request);
				expect(res.headers.get("x-cache")).toBe("BYPASS");
			}
			expect(methods).toEqual(["HEAD", "HEAD", "HEAD"]);
			expect(cache.size()).toBe(0);
		});

		it("never stores an answer that sets a cookie", async () => {
			const { handler, cache } = setup(
				() =>
					new Response("<p>x</p>", {
						headers: { "content-type": "text/html", "set-cookie": "a=b" },
					}),
			);
			await handler(head("/"));
			expect(cache.size()).toBe(0);
		});
	});

	it("hit keeps link and cache-control", async () => {
		const { handler } = setup(
			() =>
				new Response("<p>x</p>", {
					headers: {
						"content-type": "text/html",
						link: "</a.css>; rel=preload; as=style",
						"cache-control": "public, max-age=60",
						"x-secret": "no",
					},
				}),
		);
		await handler(get("/berita"));
		const hit = await handler(get("/berita"));
		expect(hit.headers.get("x-cache")).toBe("HIT");
		expect(hit.headers.get("link")).toBe("</a.css>; rel=preload; as=style");
		expect(hit.headers.get("cache-control")).toBe("public, max-age=60");
		expect(hit.headers.has("x-secret")).toBe(false);
	});

	describe("when rendering fails", () => {
		// A page rendered once, then the cache expires, then the render fails.
		function failing(mode: "500" | "throw") {
			let now = 0;
			let healthy = true;
			let renders = 0;
			const cache = createHtmlCache({
				max: 10,
				ttlMs: 100,
				staleMs: 10_000,
				now: () => now,
			});
			const handler = createHandler({
				cache,
				purgeToken: TOKEN,
				adminShell,
				render: async () => {
					renders += 1;
					if (healthy) {
						return new Response(
							`<script nonce="${NONCE_PLACEHOLDER}">1</script>`,
							{
								headers: {
									"content-type": "text/html",
									link: "</a.css>; rel=preload",
									"cache-control": "public, max-age=60",
								},
							},
						);
					}
					if (mode === "throw") {
						throw new Error("api down");
					}
					return new Response("<p>error page</p>", {
						status: 500,
						headers: { "content-type": "text/html" },
					});
				},
			});
			return {
				handler,
				cache,
				renders: () => renders,
				expire: () => {
					now += 200;
				},
				breakApi: () => {
					healthy = false;
				},
			};
		}

		for (const mode of ["500", "throw"] as const) {
			it(`serves the stale copy when the render fails (${mode})`, async () => {
				const f = failing(mode);
				await f.handler(get("/berita"));
				f.expire();
				f.breakApi();
				const res = await f.handler(get("/berita"));
				expect(res.status).toBe(200);
				expect(res.headers.get("x-cache")).toBe("STALE");
				expect(res.headers.get("link")).toBe("</a.css>; rel=preload");
				const n = /nonce-([^']+)'/.exec(
					res.headers.get("content-security-policy") ?? "",
				)?.[1];
				expect(await res.text()).toContain(`nonce="${n}"`);
			});
		}

		for (const mode of ["500", "throw"] as const) {
			it(`a follower of a failing leader gets the stale copy (${mode})`, async () => {
				const f = failing(mode);
				await f.handler(get("/berita"));
				f.expire();
				f.breakApi();
				const answers = await Promise.all([
					f.handler(get("/berita")),
					f.handler(get("/berita")),
				]);
				expect(answers.map((r) => r.headers.get("x-cache"))).toEqual([
					"STALE",
					"STALE",
				]);
				expect(f.renders()).toBe(2);
			});
		}

		it("stale answers are not cacheable downstream", async () => {
			const f = failing("500");
			await f.handler(get("/berita"));
			const hit = await f.handler(get("/berita"));
			expect(hit.headers.get("cache-control")).toBe("public, max-age=60");
			f.expire();
			f.breakApi();
			const answers = await Promise.all([
				f.handler(get("/berita")),
				f.handler(get("/berita")),
			]);
			for (const res of answers) {
				expect(res.headers.get("x-cache")).toBe("STALE");
				expect(res.headers.get("cache-control")).toBe("no-store");
			}
		});

		it("serves the error page when there is no stale copy", async () => {
			const f = failing("500");
			f.breakApi();
			const res = await f.handler(get("/berita"));
			expect(res.status).toBe(500);
			expect(res.headers.get("x-cache")).toBe("MISS");
			expect(await res.text()).toContain("error page");
			expect(f.cache.size()).toBe(0);
		});

		it("never serves a stale copy to a signed-in visitor", async () => {
			const f = failing("500");
			await f.handler(get("/berita"));
			f.expire();
			f.breakApi();
			const res = await f.handler(
				get("/berita", { cookie: "pranata_session=xyz" }),
			);
			expect(res.status).toBe(500);
			expect(res.headers.get("x-cache")).toBe("BYPASS");
		});

		it("does not serve a purged stale copy", async () => {
			const f = failing("500");
			await f.handler(get("/berita"));
			f.expire();
			f.breakApi();
			await f.handler(
				new Request("http://localhost/_internal/cache/purge", {
					method: "POST",
					headers: { "x-pranata-purge-token": TOKEN },
				}),
			);
			expect((await f.handler(get("/berita"))).status).toBe(500);
		});
	});

	it("a leader that leaves does not fail the visitors waiting on its render", async () => {
		for (const method of ["GET", "HEAD"]) {
			let release: () => void = () => {};
			const gate = new Promise<void>((resolve) => {
				release = resolve;
			});
			const rendered: Request[] = [];
			const cache = createHtmlCache({});
			const handler = createHandler({
				cache,
				purgeToken: TOKEN,
				adminShell,
				// As TanStack Start does, the render stops when its request aborts.
				render: async (request) => {
					rendered.push(request);
					await new Promise<void>((resolve, reject) => {
						const abort = () => reject(request.signal.reason);
						if (request.signal.aborted) abort();
						request.signal.addEventListener("abort", abort);
						gate.then(resolve);
					});
					return new Response("<p>ok</p>", {
						headers: { "content-type": "text/html" },
					});
				},
			});
			const visitor = new AbortController();
			const leader = handler(
				new Request("http://localhost/berita?utm_source=wa", {
					method,
					headers: { "accept-language": "id" },
					signal: visitor.signal,
				}),
			).catch(() => null);
			const follower = handler(get("/berita"));
			visitor.abort();
			release();
			expect((await follower).status).toBe(200);
			await leader;
			expect(cache.size()).toBe(1);
			expect(rendered.map((r) => [r.method, r.url])).toEqual([
				["GET", "http://localhost/berita?utm_source=wa"],
			]);
			expect(rendered[0]?.headers.get("accept-language")).toBe("id");
		}
	});

	it("a throwing leader render rejects followers and clears inflight", async () => {
		let renders = 0;
		const handler = createHandler({
			cache: createHtmlCache({}),
			purgeToken: TOKEN,
			adminShell,
			render: async () => {
				renders += 1;
				if (renders === 1) {
					await new Promise((r) => setTimeout(r, 10));
					throw new Error("boom");
				}
				return new Response("<p>ok</p>", {
					headers: { "content-type": "text/html" },
				});
			},
		});
		const settled = await Promise.allSettled([
			handler(get("/")),
			handler(get("/")),
			handler(get("/")),
		]);
		expect(settled.map((r) => r.status)).toEqual([
			"rejected",
			"rejected",
			"rejected",
		]);
		expect(renders).toBe(1);
		// The in-flight entry is gone: the next request renders afresh.
		const next = await handler(get("/"));
		expect(next.status).toBe(200);
		expect(renders).toBe(2);
	});
});
