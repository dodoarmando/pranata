import { getCsrfToken } from "@/lib/csrf";
import type { Problem } from "./generated/model";

// Thrown for every non-2xx response. Pages call `messageFor(err.messageCode)`.
export class ApiError extends Error {
	readonly status: number;
	readonly code: string;
	readonly problem: Problem | null;
	// The code to show the user: a validation problem's `code` is always
	// `validation_failed`, so the first field error says more.
	readonly messageCode: string;

	constructor(status: number, problem: Problem | null) {
		super(problem?.title ?? `HTTP ${status}`);
		this.name = "ApiError";
		this.status = status;
		this.code = problem?.code ?? "internal_error";
		this.problem = problem;
		this.messageCode = problem?.errors?.[0]?.code ?? this.code;
	}
}

// The code to show for a thrown value, or null when it is not an API problem.
// The one place that checks for `ApiError`.
export function errorCode(error: unknown): string | null {
	return error instanceof ApiError ? error.messageCode : null;
}

// Error type for the generated react-query hooks (Orval picks this export up).
export type ErrorType<_E> = ApiError;
export type BodyType<T> = T;

// On the server there is no page origin to resolve /api against.
function serverApiOrigin(): string {
	return process.env.PRANATA_API_INTERNAL_URL || "http://127.0.0.1:8080";
}

function resolveUrl(url: string): string {
	return typeof window === "undefined" ? `${serverApiOrigin()}${url}` : url;
}

const SERVER_TIMEOUT_MS = 5_000;

// A slow or unreachable API on the server. The synthetic problem keeps
// `errorCode()` answering `api_unavailable`.
function unavailable(): ApiError {
	return new ApiError(504, {
		type: "about:blank",
		title: "API unavailable",
		status: 504,
		code: "api_unavailable",
	});
}

// Null when an error answer carries no problem.
function parseProblem(body: string): Problem | null {
	try {
		return JSON.parse(body) as Problem;
	} catch {
		return null;
	}
}

// Fetch mutator used by every generated hook (see orval.config.ts).
export async function apiFetch<T>(
	url: string,
	options: RequestInit = {},
): Promise<T> {
	const headers = new Headers(options.headers);
	const method = (options.method ?? "GET").toUpperCase();
	const csrf = getCsrfToken();
	// The API requires the token on every non-GET admin request and on logout;
	// sending it on any unsafe request is harmless and keeps this rule simple.
	if (csrf && method !== "GET" && method !== "HEAD") {
		headers.set("x-csrf-token", csrf);
	}

	// On the server a failed request or body read is reported as
	// `api_unavailable`; a caller that brought its own signal handles its own
	// aborts.
	const guarded = typeof window === "undefined" && !options.signal;
	// During SSR a hung API must not hang the page: give up after five seconds.
	const timeout = guarded ? new AbortController() : null;
	const timer = timeout
		? setTimeout(() => timeout.abort(), SERVER_TIMEOUT_MS)
		: null;
	const signal = options.signal ?? timeout?.signal ?? null;

	try {
		let response: Response;
		try {
			response = await fetch(resolveUrl(url), {
				...options,
				headers,
				...(signal ? { signal } : {}),
				credentials: "include",
			});
		} catch (error) {
			throw guarded ? unavailable() : error;
		}

		// A body that does not arrive whole is a failed fetch, not an answer:
		// a 404 cut off midway must not read as "nothing to show".
		const receive = async <B>(body: Promise<B>): Promise<B> => {
			try {
				return await body;
			} catch (error) {
				throw guarded ? unavailable() : error;
			}
		};

		if (!response.ok) {
			// Elsewhere an unreadable problem still leaves the answer's status.
			const body = guarded
				? await receive(response.text())
				: await response.text().catch(() => "");
			throw new ApiError(response.status, parseProblem(body));
		}
		if (response.status === 204) {
			return undefined as T;
		}
		const type = response.headers.get("content-type") ?? "";
		// `updated_at` and other strings pass through untouched: no Date parsing.
		return (
			type.includes("json")
				? JSON.parse(await receive(response.text()))
				: await receive(response.blob())
		) as T;
	} finally {
		// The timer also bounds reading the body.
		if (timer) {
			clearTimeout(timer);
		}
	}
}
