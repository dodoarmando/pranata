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

	it("a 422 is absorbed only when asked", async () => {
		const refused = () => Promise.reject(problem(422, "year_out_of_range"));
		await expect(optional(refused())).rejects.toBeInstanceOf(ApiError);
		expect(await optional(refused(), [404, 422])).toBeNull();
		// An absorb list replaces the default: a 404 is then thrown.
		await expect(
			optional(Promise.reject(problem(404, "welcome_empty")), [422]),
		).rejects.toBeInstanceOf(ApiError);
	});

	it("any other error is thrown", async () => {
		const error = problem(504, "api_unavailable");
		await expect(optional(Promise.reject(error))).rejects.toBe(error);
		const crash = new TypeError("boom");
		await expect(optional(Promise.reject(crash))).rejects.toBe(crash);
	});
});
