// Copies the admin app's assets (dist/admin/admin-app/) into the public
// static root (dist/client/admin-app/), where the web server serves them as
// files. The admin's index.html stays in dist/admin: the server answers
// admin addresses with it, never as a static file (ADR 0010).
import { cpSync, existsSync, rmSync } from "node:fs";

const from = new URL("../dist/admin/admin-app/", import.meta.url);
const to = new URL("../dist/client/admin-app/", import.meta.url);

if (!existsSync(from)) {
	throw new Error(
		"dist/admin/admin-app is missing: run `rsbuild build -c rsbuild.admin.config.ts` first",
	);
}
rmSync(to, { recursive: true, force: true });
cpSync(from, to, { recursive: true });
