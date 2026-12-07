import { afterEach, beforeEach, describe, expect, it } from "@rstest/core";
import { errorCode } from "@/api/fetcher";
import {
	UploadTimeout,
	uploadEnvironment,
	uploadWithProgress,
} from "./upload-request";

// A hand-driven XMLHttpRequest: the tests decide when progress and the
// response arrive.
class FakeXhr {
	static last: FakeXhr;
	upload: { onprogress: ((event: unknown) => void) | null } = {
		onprogress: null,
	};
	onload: (() => void) | null = null;
	onerror: (() => void) | null = null;
	onabort: (() => void) | null = null;
	status = 0;
	responseText = "";
	headers: Record<string, string> = {};
	aborted = false;
	body: unknown;
	method = "";
	url = "";

	constructor() {
		FakeXhr.last = this;
	}
	open(method: string, url: string) {
		this.method = method;
		this.url = url;
	}
	setRequestHeader(name: string, value: string) {
		this.headers[name] = value;
	}
	send(body: unknown) {
		this.body = body;
	}
	abort() {
		this.aborted = true;
		this.onabort?.();
	}
	progress(loaded: number, total: number) {
		this.upload.onprogress?.({ lengthComputable: true, loaded, total });
	}
	respond(status: number, body: unknown) {
		this.status = status;
		this.responseText = JSON.stringify(body);
		this.onload?.();
	}
}

const original = globalThis.XMLHttpRequest;
const originalEnv = { ...uploadEnvironment };

beforeEach(() => {
	globalThis.XMLHttpRequest = FakeXhr as unknown as typeof XMLHttpRequest;
});
afterEach(() => {
	globalThis.XMLHttpRequest = original;
	Object.assign(uploadEnvironment, originalEnv);
});

const blob = new Blob(["x"]);

describe("uploadWithProgress", () => {
	it("posts the multipart form and reports real progress", async () => {
		const seen: number[] = [];
		const promise = uploadWithProgress(blob, "foto.jpg", "image", {
			onProgress: (fraction) => seen.push(fraction),
		});
		const xhr = FakeXhr.last;
		expect(xhr.method).toBe("POST");
		expect(xhr.url).toBe("/api/admin/media");
		const form = xhr.body as FormData;
		expect(form.get("kind")).toBe("image");
		expect((form.get("file") as File).name).toBe("foto.jpg");
		xhr.progress(50, 100);
		xhr.progress(100, 100);
		xhr.respond(201, { id: "a1", status: "pending" });
		expect(await promise).toEqual({ id: "a1", status: "pending" });
		expect(seen).toEqual([0.5, 1]);
	});

	it("rejects with UploadTimeout when nothing answers in time", async () => {
		const promise = uploadWithProgress(blob, "foto.jpg", "image", {
			timeoutMs: 20,
		});
		await expect(promise).rejects.toBeInstanceOf(UploadTimeout);
		expect(FakeXhr.last.aborted).toBe(true);
	});

	it("sends a 401 through the central redirect", async () => {
		const moved: string[] = [];
		uploadEnvironment.currentPath = () => "/admin/desa/profil";
		uploadEnvironment.navigate = (to) => moved.push(to);
		const promise = uploadWithProgress(blob, "foto.jpg", "image");
		FakeXhr.last.respond(401, {
			code: "unauthenticated",
			status: 401,
			title: "x",
			type: "x",
		});
		await expect(promise).rejects.toMatchObject({ status: 401 });
		expect(moved).toEqual(["/masuk?ke=%2Fadmin%2Fdesa%2Fprofil"]);
	});

	it("rejects a 413 with the problem code", async () => {
		const promise = uploadWithProgress(blob, "foto.jpg", "image");
		FakeXhr.last.respond(413, {
			code: "file_too_large",
			status: 413,
			title: "x",
			type: "x",
		});
		const error = await promise.catch((e: unknown) => e);
		expect(errorCode(error)).toBe("file_too_large");
	});

	it("rejects a 2xx answer that is not json (a captive portal)", async () => {
		const promise = uploadWithProgress(blob, "foto.jpg", "image");
		FakeXhr.last.status = 200;
		FakeXhr.last.responseText = "<html>Masuk ke Wi-Fi</html>";
		FakeXhr.last.onload?.();
		await expect(promise).rejects.toBeInstanceOf(TypeError);
	});

	it("aborts when the signal fires", async () => {
		const controller = new AbortController();
		const promise = uploadWithProgress(blob, "foto.jpg", "image", {
			signal: controller.signal,
		});
		controller.abort();
		await expect(promise).rejects.toMatchObject({ name: "AbortError" });
		expect(FakeXhr.last.aborted).toBe(true);
	});
});
