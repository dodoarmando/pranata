import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "../../..");

export const ORIGIN = `https://localhost:${process.env.PRANATA_E2E_PORT ?? "8443"}`;
export const NOINIT_ORIGIN = `https://localhost:${process.env.PRANATA_E2E_NOINIT_PORT ?? "8444"}`;

// Where auth.setup.ts saves a signed-in session (target/ is git-ignored).
export function sessionFile(name: string): string {
	return resolve(repoRoot, `target/e2e/session-${name}.json`);
}

export const ADMIN_USERNAME = "e2e";
export const ADMIN_PASSWORD = "e2e-password-123";
// Written by the admin spec (admin-profile.spec.ts); no other spec reads it.
export const OVERVIEW_TEXT = "Ringkasan desa dari pengujian ujung ke ujung.";
export const VILLAGE_HEADING = "Desa Sorek II";

// The Access Link is the full /akses#token URL written by stack.sh.
export function accessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link.txt"),
		"utf8",
	).trim();
}

// A second Administrator, kept for the Users spec; its link is still unused.
export const USERS_ADMIN_USERNAME = "akses";
export const USERS_ADMIN_PASSWORD = "akses-password-123";

export function usersAdminAccessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link-users.txt"),
		"utf8",
	).trim();
}

// A third Administrator, for the Passkey spec.
export const PASSKEY_ADMIN_USERNAME = "sandi";
export const PASSKEY_ADMIN_PASSWORD = "sandi-password-123";

export function passkeyAdminAccessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link-passkey.txt"),
		"utf8",
	).trim();
}

// A fourth Administrator, for the Village spec.
export const VILLAGE_ADMIN_USERNAME = "desa";
export const VILLAGE_ADMIN_PASSWORD = "desa-password-123";

export function villageAdminAccessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link-village.txt"),
		"utf8",
	).trim();
}

// A fifth and a sixth, for the website content specs (R1-C): content.spec.ts
// uses the first, website.spec.ts the second.
export const WEBSITE_ADMIN_USERNAME = "situs";
export const WEBSITE_ADMIN_PASSWORD = "situs-password-123";

export function websiteAdminAccessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link-website.txt"),
		"utf8",
	).trim();
}

export const WEBSITE_ADMIN2_USERNAME = "situs2";
export const WEBSITE_ADMIN2_PASSWORD = "situs2-password-123";

export function websiteAdmin2AccessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link-website-2.txt"),
		"utf8",
	).trim();
}

// A seventh, for the site seed (e2e/seed/run.ts): it signs in once and leaves
// the other Administrators' sign-in bursts alone.
export const SEED_ADMIN_USERNAME = "isi";
export const SEED_ADMIN_PASSWORD = "isi-password-123";

export function seedAdminAccessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link-seed.txt"),
		"utf8",
	).trim();
}

// A User of population data that e2e/seed/run.ts creates, for compat.spec.ts,
// which sets the password: the previous release knows none of this Role's
// Permissions.
export const RESIDENT_USER = {
	username: "pendataan",
	password: "pendataan-password-123",
	role: "Petugas Penduduk",
	permissions: ["resident.read", "resident.write"],
} as const;

// What e2e/seed/run.ts records for the specs: mostly the slugs of the content
// it made.
export type SiteSeedFile = {
	newsSlug: string;
	newsNoCoverSlug: string;
	movedNewsSlug: string;
	movedNewsTarget: string;
	newsSlugs: string[];
	announcementSlug: string;
	endedAnnouncementOldSlug: string;
	eventSlug: string;
	cancelledEventSlug: string;
	pastEventSlug: string;
	pageSlugs: { history: string; information: string };
	albumSlug: string;
	categoryId: string;
	// RESIDENT_USER's Access Link, for compat.spec.ts to redeem.
	residentUserLink: string;
};

export function siteSeed(): SiteSeedFile {
	return JSON.parse(
		readFileSync(resolve(repoRoot, "target/e2e/site-seed.json"), "utf8"),
	) as SiteSeedFile;
}

// The first Administrator of the --no-init pod, which has no Village yet.
export const SETUP_ADMIN_USERNAME = "siap";
export const SETUP_ADMIN_PASSWORD = "siap-password-123";

export function setupAdminAccessLink(): string {
	return readFileSync(
		resolve(repoRoot, "target/e2e/access-link-setup.txt"),
		"utf8",
	).trim();
}

export function stackScript(action: "up" | "down", noInit = false): void {
	const args = [resolve(repoRoot, "infra/dev/stack.sh"), action];
	if (noInit) args.push("--no-init");
	execFileSync("bash", args, { stdio: "inherit" });
}
