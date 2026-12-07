import { ApiError } from "@/api/fetcher";
import type { MediaAsset, Problem } from "@/api/generated/model";
import { getCsrfToken } from "@/lib/csrf";
import { expiryRedirect } from "@/lib/session-expiry";

export const UPLOAD_TIMEOUT_MS = 120_000;
const UPLOAD_URL = "/api/admin/media";

// No answer within the time allowed.
export class UploadTimeout extends Error {
	constructor() {
		super("upload timed out");
		this.name = "UploadTimeout";
	}
}

// Where the browser is and how it leaves; replaced in tests.
export const uploadEnvironment = {
	currentPath: () => window.location.pathname + window.location.search,
	navigate: (to: string) => window.location.assign(to),
};

function readProblem(text: string): Problem | null {
	try {
		return JSON.parse(text) as Problem;
	} catch {
		return null;
	}
}

// `fetch` cannot report upload progress, so this one request uses XHR. It
// bypasses the react-query error handler, so an expired session (401) is sent
// to sign-in here, with the same rule and the same return address.
export function uploadWithProgress(
	file: Blob,
	name: string,
	kind: "image" | "document",
	opts: {
		onProgress?: (fraction: number) => void;
		signal?: AbortSignal;
		timeoutMs?: number;
	} = {},
): Promise<MediaAsset> {
	const { onProgress, signal, timeoutMs = UPLOAD_TIMEOUT_MS } = opts;
	return new Promise<MediaAsset>((resolve, reject) => {
		if (signal?.aborted) {
			reject(new DOMException("Aborted", "AbortError"));
			return;
		}
		const xhr = new XMLHttpRequest();
		let timedOut = false;
		const timer = setTimeout(() => {
			timedOut = true;
			xhr.abort();
		}, timeoutMs);
		const onAbort = () => xhr.abort();
		const finish = () => {
			clearTimeout(timer);
			signal?.removeEventListener("abort", onAbort);
		};
		signal?.addEventListener("abort", onAbort, { once: true });

		xhr.open("POST", UPLOAD_URL);
		const csrf = getCsrfToken();
		if (csrf) xhr.setRequestHeader("x-csrf-token", csrf);
		xhr.withCredentials = true;
		xhr.upload.onprogress = (event) => {
			if (event.lengthComputable && event.total > 0) {
				onProgress?.(event.loaded / event.total);
			}
		};
		xhr.onload = () => {
			finish();
			if (xhr.status >= 200 && xhr.status < 300) {
				// A captive portal answers 200 with a page: settle, never hang.
				try {
					resolve(JSON.parse(xhr.responseText) as MediaAsset);
				} catch {
					reject(new TypeError("unreadable response"));
				}
				return;
			}
			const problem = readProblem(xhr.responseText);
			if (xhr.status === 401) {
				const target = expiryRedirect(
					problem?.code ?? "unauthenticated",
					uploadEnvironment.currentPath(),
				);
				if (target) uploadEnvironment.navigate(target);
			}
			reject(new ApiError(xhr.status, problem));
		};
		xhr.onerror = () => {
			finish();
			reject(new TypeError("network error"));
		};
		xhr.onabort = () => {
			finish();
			reject(
				timedOut
					? new UploadTimeout()
					: new DOMException("Aborted", "AbortError"),
			);
		};

		const form = new FormData();
		form.append("file", file, name);
		form.append("kind", kind);
		xhr.send(form);
	});
}
