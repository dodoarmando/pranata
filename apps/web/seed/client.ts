import { readFileSync } from "node:fs";
import { basename } from "node:path";
import {
	getLoginUrl,
	getSetPasswordWithAccessLinkUrl,
} from "../src/api/generated/auth/auth";
import {
	getGetMediaUrl,
	getUploadMediaUrl,
} from "../src/api/generated/media/media";

// Bun's fetch takes `tls` (to accept the e2e pod's internal CA); the DOM
// typings do not know it, so the option bag is typed once, here.
type BunRequestInit = RequestInit & { tls: { rejectUnauthorized: boolean } };

export type SignIn = {
	origin: string;
	username: string;
	password: string;
	// A first Administrator's /akses#token link, redeemed with `password` first.
	accessLink?: string;
	// Accept an untrusted certificate: only for the e2e pods' internal CA.
	insecureTls: boolean;
};

const READY_TIMEOUT_MS = 60_000;

// A signed-in Administrator for the e2e and demo seeds: it redeems an Access
// Link, signs in once and keeps the session cookie and the CSRF token. The seed
// signs in once because sign-ins share a per-IP burst with the specs.
export class SeedClient {
	private constructor(
		private readonly origin: string,
		private readonly insecureTls: boolean,
		private readonly cookie: string,
		private readonly csrf: string,
	) {}

	static async signIn({
		origin,
		username,
		password,
		accessLink,
		insecureTls,
	}: SignIn): Promise<SeedClient> {
		const json = { "content-type": "application/json" };
		if (accessLink) {
			const token = new URL(accessLink).hash.slice(1);
			// A link that was redeemed by an earlier (interrupted) run is refused;
			// the password is already set then, so the sign-in below still works.
			await rawFetch(origin, insecureTls, getSetPasswordWithAccessLinkUrl(), {
				method: "POST",
				headers: json,
				body: JSON.stringify({ token, password }),
			});
		}
		const login = await rawFetch(origin, insecureTls, getLoginUrl(), {
			method: "POST",
			headers: json,
			body: JSON.stringify({ username, password }),
		});
		if (!login.ok) {
			throw new Error(
				`seed: sign-in failed: POST ${getLoginUrl()} -> ${login.status} ${await login.text()}`,
			);
		}
		const cookie = login.headers
			.getSetCookie()
			.map((line) => line.split(";")[0])
			.join("; ");
		const body = (await login.json()) as { csrf_token: string };
		return new SeedClient(origin, insecureTls, cookie, body.csrf_token);
	}

	get<T>(path: string): Promise<T> {
		return this.send<T>("GET", path);
	}

	post<T>(path: string, body?: unknown): Promise<T> {
		return this.send<T>("POST", path, body);
	}

	put<T>(path: string, body: unknown): Promise<T> {
		return this.send<T>("PUT", path, body);
	}

	patch<T>(path: string, body: unknown): Promise<T> {
		return this.send<T>("PATCH", path, body);
	}

	// Uploads a file as a media asset and answers with the asset (not ready yet).
	async upload(
		path: string,
		kind: "image" | "document",
		file: string,
	): Promise<{ id: string; status: string }> {
		const form = new FormData();
		form.append("kind", kind);
		const type = kind === "document" ? "application/pdf" : "image/jpeg";
		form.append(
			"file",
			new Blob([readFileSync(file)], { type }),
			basename(file),
		);
		const res = await rawFetch(this.origin, this.insecureTls, path, {
			method: "POST",
			headers: { cookie: this.cookie, "x-csrf-token": this.csrf },
			body: form,
		});
		return this.read(res, "POST", path);
	}

	// Polls the asset until its variants are processed, for up to 60 s.
	async waitReady(assetId: string): Promise<void> {
		const deadline = Date.now() + READY_TIMEOUT_MS;
		while (Date.now() < deadline) {
			const asset = await this.get<{ status: string }>(getGetMediaUrl(assetId));
			if (asset.status === "ready") return;
			if (asset.status === "failed") {
				throw new Error(`seed: asset ${assetId} failed to process`);
			}
			await new Promise((resolve) => setTimeout(resolve, 500));
		}
		throw new Error(`seed: asset ${assetId} not ready after 60 s`);
	}

	// Uploads an image or document and waits until it is usable.
	async uploadReady(kind: "image" | "document", file: string): Promise<string> {
		const asset = await this.upload(getUploadMediaUrl(), kind, file);
		await this.waitReady(asset.id);
		return asset.id;
	}

	private async send<T>(
		method: string,
		path: string,
		body?: unknown,
	): Promise<T> {
		const headers: Record<string, string> = {
			cookie: this.cookie,
			"x-csrf-token": this.csrf,
		};
		if (body !== undefined) headers["content-type"] = "application/json";
		const res = await rawFetch(this.origin, this.insecureTls, path, {
			method,
			headers,
			body: body === undefined ? undefined : JSON.stringify(body),
		});
		return this.read(res, method, path);
	}

	private async read<T>(
		res: Response,
		method: string,
		path: string,
	): Promise<T> {
		if (!res.ok) {
			throw new Error(
				`seed: ${method} ${path} -> ${res.status} ${await res.text()}`,
			);
		}
		const text = await res.text();
		return (text ? JSON.parse(text) : undefined) as T;
	}
}

// A request that names itself when it cannot reach the server at all.
async function rawFetch(
	origin: string,
	insecureTls: boolean,
	path: string,
	init: RequestInit,
): Promise<Response> {
	const options: BunRequestInit = {
		...init,
		tls: { rejectUnauthorized: !insecureTls },
	};
	try {
		return await fetch(`${origin}${path}`, options);
	} catch (error) {
		throw new Error(
			`seed: ${init.method ?? "GET"} ${path} failed: ${(error as Error).message}`,
		);
	}
}
