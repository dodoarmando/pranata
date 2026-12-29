import { useRouteContext, useRouter } from "@tanstack/react-router";
import { useEffect } from "react";
import { actionMessage } from "@/admin/government/error-message";
import { useGetPopulationStatus } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { can } from "@/lib/permissions";

/**
 * Follows a lock or its undo by somebody else: the session is then read again,
 * which changes the menu and leads away from a screen that is gone (D-78). To
 * whoever may change residents it also says when the status does not come, as
 * what depends on it is left out.
 */
export function LockWatch() {
	const { session } = useRouteContext({ from: "/admin" });
	const router = useRouter();
	const status = useGetPopulationStatus();
	const locked = status.data?.locked;
	const known = session.population_locked;
	useEffect(() => {
		if (locked !== undefined && locked !== known) void router.invalidate();
	}, [locked, known, router]);
	if (!status.isError || !can(session, "resident.write")) return null;
	return (
		<div role="alert" className="flex flex-wrap items-center gap-3 text-sm">
			<span className="text-destructive">
				Status penguncian data gagal dimuat. {actionMessage(status.error)}
			</span>
			<Button
				type="button"
				variant="outline"
				size="sm"
				onClick={() => void status.refetch()}
			>
				Coba lagi
			</Button>
		</div>
	);
}
