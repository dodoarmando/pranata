import { describe, expect, it } from "@rstest/core";
import { isNotFound, isRedirect } from "@tanstack/react-router";
import { ApiError } from "@/api/fetcher";
import { loadDetail } from "./load-detail";

const problem = (status: number, code: string) =>
	new ApiError(status, { type: "about:blank", title: code, status, code });

async function thrown(run: Promise<unknown>): Promise<unknown> {
	try {
		await run;
	} catch (error) {
		return error;
	}
	throw new Error("expected a throw");
}

describe("loadDetail", () => {
	it("passes the item through", async () => {
		const item = await loadDetail(
			async () => ({ result: "found", item: { title: "Judul" } }),
			"/berita/$slug",
		);
		expect(item).toEqual({ title: "Judul" });
	});

	it("moved becomes a 301", async () => {
		const error = await thrown(
			loadDetail(
				async () => ({ result: "moved", slug: "judul-baru" }),
				"/berita/$slug",
			),
		);
		expect(isRedirect(error)).toBe(true);
		expect((error as Response).status).toBe(301);
		expect((error as { options: unknown }).options).toMatchObject({
			to: "/berita/$slug",
			params: { slug: "judul-baru" },
			statusCode: 301,
		});
	});

	it("404 becomes not found", async () => {
		const error = await thrown(
			loadDetail(async () => {
				throw problem(404, "not_found");
			}, "/pengumuman/$slug"),
		);
		expect(isNotFound(error)).toBe(true);
	});

	it("other errors propagate", async () => {
		const unavailable = problem(504, "api_unavailable");
		expect(
			await thrown(
				loadDetail(async () => {
					throw unavailable;
				}, "/berita/$slug"),
			),
		).toBe(unavailable);
		const crash = new TypeError("boom");
		expect(
			await thrown(
				loadDetail(async () => {
					throw crash;
				}, "/berita/$slug"),
			),
		).toBe(crash);
	});
});
