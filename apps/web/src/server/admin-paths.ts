// The addresses of the admin app (ADR 0010): the admin itself, sign-in and the
// Access Link page. Anything below /admin is the admin router's to answer,
// its own 404 included. No imports, so rsbuild.config.ts can use it for the
// dev proxy (its config loader cannot resolve `@/`).
const ADMIN_PATH = /^\/(?:admin(?:\/.*)?|masuk\/?|akses\/?)$/;

export function isAdminPath(pathname: string): boolean {
	return ADMIN_PATH.test(pathname);
}
