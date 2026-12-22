import {
	existsSync,
	mkdirSync,
	mkdtempSync,
	readdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, describe, expect, test } from "@rstest/core";
import { placeAdminAssets } from "./place-admin-assets";

let root: string;
let from: string;
let to: string;

beforeEach(() => {
	root = mkdtempSync(join(tmpdir(), "place-admin-assets-"));
	from = join(root, "admin", "admin-app");
	to = join(root, "client", "admin-app");
});
afterEach(() => rmSync(root, { recursive: true, force: true }));

function write(path: string, text: string) {
	mkdirSync(dirname(path), { recursive: true });
	writeFileSync(path, text);
}

describe("placeAdminAssets", () => {
	test("copies the files, nested ones included", () => {
		write(join(from, "index.js"), "top");
		write(join(from, "js", "async", "page.js"), "nested");

		placeAdminAssets(from, to);

		expect(readFileSync(join(to, "index.js"), "utf8")).toBe("top");
		expect(readFileSync(join(to, "js", "async", "page.js"), "utf8")).toBe(
			"nested",
		);
	});

	test("removes what an earlier build left in the destination", () => {
		write(join(from, "new.js"), "new");
		write(join(to, "js", "old.js"), "old");

		placeAdminAssets(from, to);

		expect(existsSync(join(to, "js", "old.js"))).toBe(false);
		expect(readdirSync(to)).toEqual(["new.js"]);
	});

	test("a missing source names the build command and changes nothing", () => {
		write(join(to, "old.js"), "old");

		expect(() => placeAdminAssets(from, to)).toThrow(
			"run `rsbuild build -c rsbuild.admin.config.ts` first",
		);
		expect(readdirSync(to)).toEqual(["old.js"]);
		expect(readFileSync(join(to, "old.js"), "utf8")).toBe("old");
	});
});
