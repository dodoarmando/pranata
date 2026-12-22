import { timingSafeEqual } from "node:crypto";
import { isAdminPath } from "./admin-paths";
import { cacheKey } from "./cache-key";
import { cspHeader, nonce, withNonce } from "./csp";
import type { CachedPage, HtmlCache } from "./html-cache";

export type HandlerDeps<Ctx> = {
	cache: HtmlCache;
	// Shared secret the API sends in `x-pranata-purge-token`. Empty disables purging.
	purgeToken: string;
	// The admin app's HTML shell for a nonce (createAdminShell).
	adminShell: (nonce: string) => Response;
	render: (request: Request, ctx: Ctx) => Promise<Response>;
};

const PURGE_PATH = "/_internal/cache/purge";
// Also covers the variants the admin shell does not answer (/Admin, /masuk/x):
// they render the public 404, which no cache may keep either.
const PRIVATE_SEGMENTS = new Set(["admin", "masuk", "akses", "_internal"]);
const SESSION_COOKIE = /(?:^|;\s*)pranata_session=/;
const UNCACHEABLE_CONTROL = /\b(private|no-store|no-cache)\b/i;

// Response headers stored with a page and replayed on a HIT or STALE answer.
const KEPT_HEADERS = ["link", "cache-control"];

type Rendered = {
	status: number;
	statusText: string;
	headers: Headers;
	html: string | null;
	body: ArrayBuffer | null;
};

// First path segment after percent-decoding, lowercasing and collapsing
// slashes; null when the encoding is malformed.
function firstSegment(pathname: string): string | null {
	let decoded: string;
	try {
		decoded = decodeURIComponent(pathname);
	} catch {
		return null;
	}
	const parts = decoded
		.toLowerCase()
		.split("/")
		.filter((part) => part !== "" && part !== ".");
	return parts[0] ?? "";
}

function tokenMatches(given: string | null, expected: string): boolean {
	if (!given || !expected) {
		return false;
	}
	const a = Buffer.from(given);
	const b = Buffer.from(expected);
	return a.length === b.length && timingSafeEqual(a, b);
}

// Safe to hand to another visitor: no cookie, not marked private.
function shareable(result: Rendered): boolean {
	return (
		!result.headers.has("set-cookie") &&
		!UNCACHEABLE_CONTROL.test(result.headers.get("cache-control") ?? "")
	);
}

function pageOf(result: Rendered, html: string): CachedPage {
	const headers: [string, string][] = [];
	for (const name of KEPT_HEADERS) {
		const value = result.headers.get(name);
		if (value !== null) {
			headers.push([name, value]);
		}
	}
	return { html, headers };
}

function renderedFrom(page: CachedPage): Rendered {
	return {
		status: 200,
		statusText: "",
		headers: new Headers(page.headers),
		html: page.html,
		body: null,
	};
}

function storable(result: Rendered): boolean {
	return result.status === 200 && result.html !== null && shareable(result);
}

async function buffer(response: Response): Promise<Rendered> {
	const isHtml = (response.headers.get("content-type") ?? "").includes(
		"text/html",
	);
	return {
		status: response.status,
		statusText: response.statusText,
		headers: response.headers,
		html: isHtml ? await response.text() : null,
		body: isHtml ? null : await response.arrayBuffer(),
	};
}

function toResponse(
	result: Rendered,
	cacheState: "HIT" | "MISS" | "BYPASS" | "STALE",
): Response {
	const headers = new Headers(result.headers);
	headers.set("x-cache", cacheState);
	// An expired copy must not be kept downstream as a fresh one.
	if (cacheState === "STALE") {
		headers.set("cache-control", "no-store");
	}
	const init = { status: result.status, statusText: result.statusText };
	if (result.html === null) {
		return new Response(result.body, { ...init, headers });
	}
	const n = nonce();
	// The body length changes with the nonce, and the stream is re-encoded.
	headers.delete("content-length");
	headers.delete("content-encoding");
	headers.set("content-type", "text/html; charset=utf-8");
	headers.set("content-security-policy", cspHeader(n));
	return new Response(withNonce(result.html, n), { ...init, headers });
}

// A HEAD answer: the GET's status and headers, with the GET body's length.
async function withoutBody(answer: Response): Promise<Response> {
	const headers = new Headers(answer.headers);
	headers.set(
		"content-length",
		String((await answer.arrayBuffer()).byteLength),
	);
	return new Response(null, {
		status: answer.status,
		statusText: answer.statusText,
		headers,
	});
}

export function createHandler<Ctx = undefined>(deps: HandlerDeps<Ctx>) {
	// Bumped by every purge: a render that began earlier must not repopulate.
	let generation = 0;
	const inflight = new Map<string, Promise<Rendered>>();

	const renderBuffered = async (request: Request, ctx: Ctx) =>
		buffer(await deps.render(request, ctx));

	// The answer to a cacheable GET.
	const fromCache = async (
		request: Request,
		context: Ctx,
		key: string,
	): Promise<Response> => {
		const hit = deps.cache.get(key);
		if (hit !== undefined) {
			return toResponse(renderedFrom(hit), "HIT");
		}

		// When rendering fails, an expired copy beats an error page.
		const stale = (): Response | null => {
			const copy = deps.cache.getStale(key);
			return copy ? toResponse(renderedFrom(copy), "STALE") : null;
		};

		// Single flight: concurrent misses for one key share a single render.
		const joined = inflight.get(key);
		if (joined) {
			let shared: Rendered;
			try {
				shared = await joined;
			} catch (error) {
				const fallback = stale();
				if (fallback) {
					return fallback;
				}
				throw error;
			}
			if (shared.status >= 500) {
				return stale() ?? toResponse(shared, "MISS");
			}
			if (shareable(shared)) {
				return toResponse(shared, "MISS");
			}
			// An uncacheable render (cookie, private) is never shared.
			return toResponse(await renderBuffered(request, context), "MISS");
		}

		const startedAt = generation;
		// Others wait on this render, so it must not stop when its first visitor
		// leaves: the request carries no abort signal. The API client's timeout
		// still bounds it.
		const flight = renderBuffered(
			new Request(request.url, { headers: request.headers }),
			context,
		);
		inflight.set(key, flight);
		try {
			const result = await flight;
			if (result.status >= 500) {
				return stale() ?? toResponse(result, "MISS");
			}
			if (storable(result) && generation === startedAt && result.html) {
				deps.cache.set(key, pageOf(result, result.html));
			}
			return toResponse(result, "MISS");
		} catch (error) {
			const fallback = stale();
			if (fallback) {
				return fallback;
			}
			throw error;
		} finally {
			if (inflight.get(key) === flight) {
				inflight.delete(key);
			}
		}
	};

	return async (request: Request, ctx?: Ctx): Promise<Response> => {
		const context = ctx as Ctx;
		const url = new URL(request.url);

		// The admin app renders in the browser: every one of its addresses gets
		// the same shell, before the cache is even looked at (ADR 0010).
		if (
			(request.method === "GET" || request.method === "HEAD") &&
			isAdminPath(url.pathname)
		) {
			return deps.adminShell(nonce());
		}

		const segment = firstSegment(url.pathname);

		if (segment === "_internal") {
			if (
				url.pathname === PURGE_PATH &&
				request.method === "POST" &&
				tokenMatches(
					request.headers.get("x-pranata-purge-token"),
					deps.purgeToken,
				)
			) {
				generation += 1;
				inflight.clear();
				deps.cache.purgeAll();
				return new Response(null, { status: 204 });
			}
			return new Response("Not found", { status: 404 });
		}

		const head = request.method === "HEAD";
		const cacheable =
			(request.method === "GET" || head) &&
			segment !== null &&
			!PRIVATE_SEGMENTS.has(segment) &&
			!SESSION_COOKIE.test(request.headers.get("cookie") ?? "");

		// Null for search and for parameters that are not what a page reads.
		const key = cacheable ? cacheKey(url) : null;
		if (key === null) {
			return toResponse(await renderBuffered(request, context), "BYPASS");
		}
		if (!head) {
			return fromCache(request, context, key);
		}
		// A HEAD renders, stores and shares a flight exactly as a GET would.
		const get = new Request(request, { method: "GET" });
		return withoutBody(await fromCache(get, context, key));
	};
}
