import { redirect } from "@tanstack/react-router";
import type { SessionInfo } from "@/api/generated/model";

type Opened = Readonly<{ context: { session: SessionInfo } }>;

/** For the screens of Data awal, which are gone once it is locked (D-61). */
export function onlyBeforeLock({ context }: Opened): void {
	if (context.session.population_locked) {
		throw redirect({ to: "/admin/kependudukan/rekap", replace: true });
	}
}

/** For the screens that only come with the lock. */
export function onlyAfterLock({ context }: Opened): void {
	const { resident_data, population_locked } = context.session;
	// While residents are off the screen itself says so.
	if (resident_data !== "off" && !population_locked) {
		throw redirect({ to: "/admin/kependudukan/data-awal", replace: true });
	}
}
