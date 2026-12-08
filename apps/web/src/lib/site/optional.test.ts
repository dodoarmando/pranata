import { describe, expect, it } from "@rstest/core";
import { ApiError } from "@/api/fetcher";
import { optional } from "./optional";

const problem = (status: number, code: string) =>
	new ApiError(status, { type: "about:blank", title: code, status, code });

describe("optional", () => {
	it("passes the answer through", async () => {
		expect(await optional(Promise.resolve([1]))).toEqual([1]);
	});

	it("an unprepared site is no data", async () => {
		const answer = optional(
			Promise.reject(problem(404, "village_not_initialized")),
		);
		expect(await answer).toBeNull();
	});

	it("a section's 404 is no data", async () => {
		expect(
			await optional(Promise.reject(problem(404, "welcome_empty"))),
		).toBeNull();
	});

	it("any other error is thrown", async () => {
		const error = problem(504, "api_unavailable");
		await expect(optional(Promise.reject(error))).rejects.toBe(error);
		const crash = new TypeError("boom");
		await expect(optional(Promise.reject(crash))).rejects.toBe(crash);
	});
});
