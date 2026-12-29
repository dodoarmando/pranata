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

/**
 * What to tell a User whose screen goes with a lock (`locked`) or its undo by
 * somebody else, and where they go on from there. Null for a screen that
 * stays. `guards` are the `beforeLoad` of the open routes.
 */
export function screenGone(locked: boolean, guards: readonly unknown[]) {
	if (!guards.includes(locked ? onlyBeforeLock : onlyAfterLock)) return null;
	return locked
		? ({
				news: "Data awal baru saja dikunci orang lain.",
				to: "/admin/kependudukan/rekap",
				title: "Rekap bulanan",
			} as const)
		: ({
				news: "Penguncian baru saja dibatalkan orang lain.",
				to: "/admin/kependudukan/data-awal",
				title: "Data awal",
			} as const);
}
