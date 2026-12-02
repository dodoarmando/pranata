import { describe, expect, it } from "@rstest/core";
import type { ContentStatus, Permission } from "@/api/generated/model";
import { availableActions, formatClock, formatDay } from "./content-labels";

const ME = "user-1";
const OTHER = "user-2";

function actions(
	status: ContentStatus,
	author: string,
	permissions: Permission[],
) {
	return availableActions(
		{ status, author_id: author },
		{ id: ME, permissions },
	);
}

describe("availableActions", () => {
	it("lets a writer save, submit and delete their own Draft", () => {
		expect(actions("draft", ME, ["content.write"])).toEqual([
			"save",
			"submit",
			"delete",
		]);
	});

	it("lets a writer withdraw their own Submitted item", () => {
		expect(actions("submitted", ME, ["content.write"])).toEqual([
			"save",
			"withdraw",
			"delete",
		]);
	});

	it("gives a writer nothing on their Published item", () => {
		expect(actions("published", ME, ["content.write"])).toEqual([]);
	});

	it("gives a writer nothing on somebody else's Draft", () => {
		expect(actions("draft", OTHER, ["content.write"])).toEqual([]);
	});

	it("lets a publisher publish, withdraw and delete a Submitted item", () => {
		expect(actions("submitted", OTHER, ["content.publish"])).toEqual([
			"save",
			"publish",
			"withdraw",
			"delete",
		]);
	});

	it("lets a publisher unpublish and delete a Published item", () => {
		expect(actions("published", OTHER, ["content.publish"])).toEqual([
			"save",
			"unpublish",
			"delete",
		]);
	});

	it("lets a publisher submit only their own Draft", () => {
		expect(actions("draft", ME, ["content.publish"])).toContain("submit");
		expect(actions("draft", OTHER, ["content.publish"])).not.toContain(
			"submit",
		);
	});

	it("gives a User without a content Permission nothing", () => {
		expect(actions("draft", ME, ["audit.read"])).toEqual([]);
	});
});

describe("formatDay and formatClock", () => {
	// 17:42 UTC on 14 Nov is already 00:42 on 15 Nov in WIB (UTC+7).
	const at = "2026-11-14T17:42:00Z";

	it("reads the date in the Village's time zone", () => {
		expect(formatDay(at, "Asia/Jakarta")).toBe("15 Nov 2026");
		expect(formatDay(at, "UTC")).toBe("14 Nov 2026");
	});

	it("reads the time of day in the Village's time zone", () => {
		expect(formatClock(at, "Asia/Jakarta")).toBe("00.42");
		expect(formatClock(at, "Asia/Makassar")).toBe("01.42");
	});
});
