import { afterEach, describe, expect, it, rs } from "@rstest/core";
import { getCsrfToken, setCsrfToken } from "@/lib/csrf";
import { ApiError, apiFetch, errorCode } from "./fetcher";

function mockFetch(response: Response) {
	return rs.spyOn(globalThis, "fetch").mockResolvedValue(response);
}

// Tests run in Node: stub a browser-like `window` for the client cases.
function asBrowser() {
	Object.assign(globalThis, { window: {} });
}

afterEach(() => {
	rs.restoreAllMocks();
	setCsrfToken(null);
	delete (globalThis as { window?: unknown }).window;
	delete process.env.PRANATA_API_INTERNAL_URL;
});

describe("errorCode", () => {
	it("reads the code of an api error", () => {
		const problem = {
			type: "x",
			title: "Stale",
			status: 409,
			code: "stale_write",
		};
		expect(errorCode(new ApiError(409, problem))).toBe("stale_write");
	});

	it("is null for anything else", () => {
		expect(errorCode(new Error())).toBeNull();
		expect(errorCode(null)).toBeNull();
	});
});

describe("apiFetch", () => {
	it("sends credentials and the csrf token on unsafe requests", async () => {
		asBrowser();
		setCsrfToken("tok");
		const spy = mockFetch(Response.json({ ok: true }));
		await apiFetch("/api/admin/village/profile", { method: "PUT" });
		const init = spy.mock.calls[0]?.[1] as RequestInit;
		expect(init.credentials).toBe("include");
		expect(new Headers(init.headers).get("x-csrf-token")).toBe("tok");
	});

	it("omits the csrf token on GET", async () => {
		asBrowser();
		setCsrfToken("tok");
		const spy = mockFetch(Response.json({}));
		await apiFetch("/api/auth/me", { method: "GET" });
		const init = spy.mock.calls[0]?.[1] as RequestInit;
		expect(new Headers(init.headers).has("x-csrf-token")).toBe(false);
	});

	it("returns strings such as updated_at untouched", async () => {
		mockFetch(Response.json({ updated_at: "2026-11-24T10:00:00.123456Z" }));
		const body = await apiFetch<{ updated_at: string }>("/api/x");
		expect(body.updated_at).toBe("2026-11-24T10:00:00.123456Z");
	});

	it("throws a typed error carrying the problem code", async () => {
		mockFetch(
			new Response(
				JSON.stringify({
					type: "x",
					title: "Stale",
					status: 409,
					code: "stale_write",
				}),
				{
					status: 409,
					headers: { "content-type": "application/problem+json" },
				},
			),
		);
		const err = await apiFetch("/api/x").catch((e: unknown) => e);
		expect(err).toBeInstanceOf(ApiError);
		expect((err as ApiError).code).toBe("stale_write");
		expect((err as ApiError).status).toBe(409);
	});

	it("prefers the first field error code for messageCode", async () => {
		mockFetch(
			new Response(
				JSON.stringify({
					type: "x",
					title: "Unprocessable Entity",
					status: 422,
					code: "validation_failed",
					errors: [{ field: "username", code: "username_invalid" }],
				}),
				{ status: 422 },
			),
		);
		const err = (await apiFetch("/api/x").catch((e: unknown) => e)) as ApiError;
		expect(err.code).toBe("validation_failed");
		expect(err.messageCode).toBe("username_invalid");
	});

	it("uses the problem code for messageCode without field errors", async () => {
		const plain = new ApiError(409, {
			type: "x",
			title: "Conflict",
			status: 409,
			code: "stale_write",
			errors: [],
		});
		expect(plain.messageCode).toBe("stale_write");
		expect(new ApiError(502, null).messageCode).toBe("internal_error");
	});

	it("falls back to internal_error when the body is not json", async () => {
		mockFetch(new Response("boom", { status: 502 }));
		const err = (await apiFetch("/api/x").catch((e: unknown) => e)) as ApiError;
		expect(err.code).toBe("internal_error");
	});

	it("returns undefined for 204 responses", async () => {
		mockFetch(new Response(null, { status: 204 }));
		expect(
			await apiFetch("/api/auth/logout", { method: "POST" }),
		).toBeUndefined();
	});

	it("keeps the url relative in the browser", async () => {
		asBrowser();
		const spy = mockFetch(Response.json({}));
		await apiFetch("/api/healthz");
		expect(spy.mock.calls[0]?.[0]).toBe("/api/healthz");
	});

	it("prefixes the internal api origin on the server", async () => {
		process.env.PRANATA_API_INTERNAL_URL = "http://api.internal:9000";
		const spy = mockFetch(Response.json({}));
		await apiFetch("/api/healthz");
		expect(spy.mock.calls[0]?.[0]).toBe("http://api.internal:9000/api/healthz");
	});

	it("server fetch times out after 5 s", async () => {
		rs.useFakeTimers();
		try {
			rs.spyOn(globalThis, "fetch").mockImplementation(
				(_url, init) =>
					new Promise((_resolve, reject) => {
						init?.signal?.addEventListener("abort", () =>
							reject(init.signal?.reason),
						);
					}),
			);
			const pending = apiFetch("/api/x").catch((e: unknown) => e);
			await rs.advanceTimersByTimeAsync(5_000);
			const err = (await pending) as ApiError;
			expect(err).toBeInstanceOf(ApiError);
			expect(err.status).toBe(504);
			expect(errorCode(err)).toBe("api_unavailable");
		} finally {
			rs.useRealTimers();
		}
	});

	it("maps a refused connection to api_unavailable on the server", async () => {
		rs.spyOn(globalThis, "fetch").mockRejectedValue(
			new TypeError("fetch failed"),
		);
		const err = (await apiFetch("/api/x").catch((e: unknown) => e)) as ApiError;
		expect(err.status).toBe(504);
		expect(err.code).toBe("api_unavailable");
	});

	// An answer whose headers arrived but whose body never does.
	const cutOff = (status: number) =>
		new Response(
			new ReadableStream({
				start(controller) {
					controller.error(new DOMException("aborted", "AbortError"));
				},
			}),
			{ status, headers: { "content-type": "application/json" } },
		);

	for (const status of [200, 404]) {
		it(`an aborted body read is api_unavailable (${status})`, async () => {
			mockFetch(cutOff(status));
			const err = (await apiFetch("/api/x").catch(
				(e: unknown) => e,
			)) as ApiError;
			expect(err).toBeInstanceOf(ApiError);
			expect(err.status).toBe(504);
			expect(err.code).toBe("api_unavailable");
		});
	}

	it("a body that times out is api_unavailable", async () => {
		rs.useFakeTimers();
		try {
			rs.spyOn(globalThis, "fetch").mockImplementation(async (_url, init) => {
				const body = new ReadableStream({
					start(controller) {
						init?.signal?.addEventListener("abort", () =>
							controller.error(init.signal?.reason),
						);
					},
				});
				return new Response(body, { status: 404 });
			});
			const pending = apiFetch("/api/x").catch((e: unknown) => e);
			await rs.advanceTimersByTimeAsync(5_000);
			expect(errorCode(await pending)).toBe("api_unavailable");
		} finally {
			rs.useRealTimers();
		}
	});

	it("keeps the answer's status when a body read fails in the browser", async () => {
		asBrowser();
		mockFetch(cutOff(404));
		const err = (await apiFetch("/api/x").catch((e: unknown) => e)) as ApiError;
		expect(err.status).toBe(404);
		expect(err.problem).toBeNull();
	});

	it("leaves a body failure to a caller with its own signal", async () => {
		const { signal } = new AbortController();
		mockFetch(cutOff(200));
		const err = await apiFetch("/api/x", { signal }).catch((e: unknown) => e);
		expect((err as Error).name).toBe("AbortError");
		mockFetch(cutOff(404));
		const refused = await apiFetch("/api/x", { signal }).catch(
			(e: unknown) => e,
		);
		expect((refused as ApiError).status).toBe(404);
	});

	it("keeps a caller's own signal on the server", async () => {
		const spy = mockFetch(Response.json({}));
		const signal = new AbortController().signal;
		await apiFetch("/api/x", { signal });
		expect((spy.mock.calls[0]?.[1] as RequestInit | undefined)?.signal).toBe(
			signal,
		);
	});

	it("sets no timeout in the browser", async () => {
		asBrowser();
		const spy = mockFetch(Response.json({}));
		await apiFetch("/api/x");
		expect(
			(spy.mock.calls[0]?.[1] as RequestInit | undefined)?.signal,
		).toBeUndefined();
	});

	it("never stores a csrf token during SSR", () => {
		setCsrfToken("tok");
		expect(getCsrfToken()).toBeNull();
	});
});
