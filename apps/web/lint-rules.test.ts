// Proves two lint rules on fixture files. Biome gives no diagnostics for
// stdin, so the fixtures go into a temporary folder beside a copy of the
// repository's real configuration and plugins.
import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { afterAll, beforeAll, describe, expect, test } from "@rstest/core";

const repo = resolve(import.meta.dirname, "../..");

const fixtures = {
	// ADR 0010: the admin app must not import the public site's routes.
	"apps/web/src/admin/imports-a-route.ts":
		'export { Route } from "@/routes/index";\n',
	"apps/web/src/admin/imports-a-component.ts":
		'export { Button } from "@/components/ui/button";\n',
	// D-38: no raw controls outside components/ui.
	"apps/web/src/components/raw-control.tsx":
		'export const Save = () => <button type="button">Simpan</button>;\n',
	"apps/web/src/components/ui-control.tsx": [
		'import { Button } from "@/components/ui/button";',
		"",
		"export const Save = () => <Button>Simpan</Button>;",
		"",
	].join("\n"),
};

type Diagnostic = {
	category: string;
	severity: string;
	message: string;
	location: { path: string };
};

let root: string;
let diagnostics: Diagnostic[];

beforeAll(() => {
	root = mkdtempSync(join(tmpdir(), "lint-rules-"));
	for (const name of ["biome.json", "biome-plugins", ".gitignore"]) {
		cpSync(join(repo, name), join(root, name), { recursive: true });
	}
	for (const [path, text] of Object.entries(fixtures)) {
		mkdirSync(dirname(join(root, path)), { recursive: true });
		writeFileSync(join(root, path), text);
	}
	const biome = spawnSync(
		join(repo, "node_modules/.bin/biome"),
		["lint", "--reporter=json", ...Object.keys(fixtures)],
		{ cwd: root, encoding: "utf8" },
	);
	diagnostics = JSON.parse(biome.stdout).diagnostics;
});
afterAll(() => rmSync(root, { recursive: true, force: true }));

function lint(path: keyof typeof fixtures) {
	return diagnostics
		.filter((found) => found.location.path === path)
		.map(({ category, severity, message }) => ({
			category,
			severity,
			message,
		}));
}

describe("admin import boundary", () => {
	test("an admin file must not import a public route", () => {
		expect(lint("apps/web/src/admin/imports-a-route.ts")).toEqual([
			{
				category: "lint/style/noRestrictedImports",
				severity: "error",
				message:
					"The admin app must not import the public site's routes or server; it links to them with plain <a href> (ADR 0010)",
			},
		]);
	});

	test("an admin file may import a shared component", () => {
		expect(lint("apps/web/src/admin/imports-a-component.ts")).toEqual([]);
	});
});

describe("no raw controls", () => {
	test("a raw control outside components/ui is an error", () => {
		expect(lint("apps/web/src/components/raw-control.tsx")).toEqual([
			{
				category: "plugin",
				severity: "error",
				message: "Use components from @/components/ui (ADR 0008)",
			},
		]);
	});

	test("the components/ui control passes", () => {
		expect(lint("apps/web/src/components/ui-control.tsx")).toEqual([]);
	});
});
