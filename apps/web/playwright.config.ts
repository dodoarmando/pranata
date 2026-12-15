import { defineConfig, devices } from "@playwright/test";
import { NOINIT_ORIGIN, ORIGIN } from "./e2e/stack";

// The stack (infra/dev/stack.sh) must be running; `just e2e` manages it.
// One worker, files in name order. admin-menu.spec.ts signs in as the
// Administrator whose password admin-profile.spec.ts sets, and
// fresh-site.spec.ts reads the Village setup.spec.ts creates, so each runs as
// a later project, after every other file. compat.spec.ts runs only with
// `--project compat`, against the pod `just compat` rolled back to N-1, and
// demo-seed.spec.ts only with `--project demo-seed`, against the --no-init pod
// `just seed-check` filled with the demo seed.
export default defineConfig({
	testDir: "./e2e",
	workers: 1,
	fullyParallel: false,
	forbidOnly: Boolean(process.env.CI),
	retries: process.env.CI ? 1 : 0,
	reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
	timeout: 60_000,
	expect: { timeout: 10_000 },
	use: {
		baseURL: ORIGIN,
		// Caddy's internal CA is not trusted by the browser.
		ignoreHTTPSErrors: true,
		locale: "id-ID",
		trace: "retain-on-failure",
	},
	projects: [
		{
			name: "chromium",
			testIgnore: [
				/admin-menu\.spec\.ts/,
				/fresh-site\.spec\.ts/,
				/compat\.spec\.ts/,
				/demo-seed\.spec\.ts/,
			],
			use: { ...devices["Desktop Chrome"] },
		},
		{
			// Runs after setup.spec.ts has created the Village on the --no-init pod.
			name: "fresh-site",
			testMatch: /fresh-site\.spec\.ts/,
			dependencies: ["chromium"],
			use: { ...devices["Desktop Chrome"] },
		},
		{
			name: "admin-menu",
			testMatch: /admin-menu\.spec\.ts/,
			dependencies: ["chromium"],
			use: { ...devices["Desktop Chrome"] },
		},
		{
			// Not in a plain `playwright test`: it needs the swapped pod.
			name: "compat",
			testMatch: /compat\.spec\.ts/,
			default: false,
			use: { ...devices["Desktop Chrome"] },
		},
		{
			// Not in a plain `playwright test`: it needs the demo-seeded pod.
			name: "demo-seed",
			testMatch: /demo-seed\.spec\.ts/,
			default: false,
			use: { ...devices["Desktop Chrome"], baseURL: NOINIT_ORIGIN },
		},
	],
});
