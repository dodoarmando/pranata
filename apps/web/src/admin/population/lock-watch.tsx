import { useQueryClient } from "@tanstack/react-query";
import {
	Link,
	useMatches,
	useRouteContext,
	useRouter,
} from "@tanstack/react-router";
import { useEffect } from "react";
import { actionMessage } from "@/admin/government/error-message";
import { screenGone } from "@/admin/population/baseline-guard";
import { useHasUnsaved } from "@/admin/unsaved-guard";
import { errorCode } from "@/api/fetcher";
import { useGetPopulationStatus } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { can } from "@/lib/permissions";

// What a request is refused with when the data was locked, or unlocked, since
// the screen was opened.
const MOVED = new Set([
	"population_locked",
	"population_not_locked",
	"members_fixed",
	"use_a_move",
]);

/**
 * Follows a lock or its undo by somebody else: the session is then read again,
 * which changes the menu and leads away from a screen that is gone (D-78). That
 * waits while a form holds unsaved input, which would be lost without a
 * question. To whoever may change residents it also says when the status does
 * not come, as what depends on it is left out.
 */
export function LockWatch() {
	const { session } = useRouteContext({ from: "/admin" });
	const router = useRouter();
	const client = useQueryClient();
	const status = useGetPopulationStatus();
	const { refetch } = status;
	const locked = status.data?.locked;
	const moved = locked !== undefined && locked !== session.population_locked;
	const unsaved = useHasUnsaved();
	const guards = useMatches().map(
		({ routeId }) => router.routesById[routeId]?.options.beforeLoad,
	);
	const gone = moved && unsaved ? screenGone(locked, guards) : null;

	useEffect(() => {
		if (moved && !unsaved) void router.invalidate();
	}, [moved, unsaved, router]);

	useEffect(
		() =>
			client.getMutationCache().subscribe((event) => {
				if (event.type !== "updated" || event.action.type !== "error") return;
				if (MOVED.has(errorCode(event.action.error) ?? "")) void refetch();
			}),
		[client, refetch],
	);

	return (
		<>
			{gone ? (
				<p
					role="alert"
					className="rounded-lg bg-warning-tint px-4 py-3 text-sm/relaxed text-warning"
				>
					{gone.news} Isian ini tidak dapat disimpan lagi. Salin yang masih
					diperlukan, lalu buka{" "}
					<Link
						to={gone.to}
						className="font-medium underline underline-offset-4"
					>
						{gone.title}
					</Link>
					.
				</p>
			) : null}
			{status.isError && can(session, "resident.write") ? (
				<div role="alert" className="flex flex-wrap items-center gap-3 text-sm">
					<span className="text-destructive">
						Status penguncian data gagal dimuat. {actionMessage(status.error)}
					</span>
					<Button
						type="button"
						variant="outline"
						size="sm"
						onClick={() => void refetch()}
					>
						Coba lagi
					</Button>
				</div>
			) : null}
		</>
	);
}
