import { defineConfig, devices } from "@playwright/test";
import { NOINIT_ORIGIN, ORIGIN } from "./e2e/stack";

// The stack (infra/dev/stack.sh) must be running and seeded (load/seed.sh);
// `just e2e` manages both. One worker, tests of a file in order.
//
// Projects run in this order, whatever the worker count, because the admin
// specs change records the public specs read (Village Settings, profile, map,
// home hero):
//   setup          saves the signed-in sessions (e2e/helpers/arrange.ts);
//   chromium       the public and other specs, on the seeded site;
//   admin-profile  alone, with nothing else running on the pod: it writes the
//                  profile, as village.spec.ts does, and its cache test expects
//                  x-cache HIT then MISS, which any other purge would break;
//   admin          access, village, content, website, admin-menu,
//                  population, population-import and
//                  population-search;
//   population-locked  last, for good: it locks the Baseline, after which the
//                  specs of admin can no longer type or delete a Family;
//   population-events  after it, as events and moves are only recorded once
//                  the Baseline is locked, and are never deleted again;
//   population-books  after those, the months and the Temporary Stays, which
//                  read what the others left and change nothing of it.
// fresh-site.spec.ts reads the Village setup.spec.ts creates, so it follows
// chromium. To run admin specs again on a used pod, skip the earlier projects,
// whose assertions the admin specs have since changed:
//   bunx playwright test --project setup
//   bunx playwright test --project admin --no-deps village.spec.ts
// That does not work for the population specs once population-locked has run:
// it records a death, so the Baseline stays locked. They need a new seed.
// population-events makes Families of its own, so it can run again, and so can
// population-books.
//
// compat.spec.ts runs only with `--project compat`, against the pod
// `just compat` rolled back to N-1, and demo-seed.spec.ts only with
// `--project demo-seed`, against the --no-init pod `just seed-check` filled with
// the demo seed.
const ADMIN_SPECS =
	/\/(access|village|content|website|admin-menu|population|population-import|population-search)\.spec\.ts/;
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
		{ name: "setup", testMatch: /auth\.setup\.ts/ },
		{
			name: "chromium",
			testIgnore: [
				ADMIN_SPECS,
				/admin-profile\.spec\.ts/,
				/population-(locked|events|books)\.spec\.ts/,
				/fresh-site\.spec\.ts/,
				/compat\.spec\.ts/,
				/demo-seed\.spec\.ts/,
			],
			dependencies: ["setup"],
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
			name: "admin-profile",
			testMatch: /admin-profile\.spec\.ts/,
			dependencies: ["chromium"],
			use: { ...devices["Desktop Chrome"] },
		},
		{
			name: "admin",
			testMatch: ADMIN_SPECS,
			dependencies: ["admin-profile"],
			use: { ...devices["Desktop Chrome"] },
		},
		{
			name: "population-locked",
			testMatch: /population-locked\.spec\.ts/,
			dependencies: ["admin"],
			use: { ...devices["Desktop Chrome"] },
		},
		{
			name: "population-events",
			testMatch: /population-events\.spec\.ts/,
			dependencies: ["population-locked"],
			use: { ...devices["Desktop Chrome"] },
		},
		{
			name: "population-books",
			testMatch: /population-(months|stays)\.spec\.ts/,
			dependencies: ["population-events"],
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
