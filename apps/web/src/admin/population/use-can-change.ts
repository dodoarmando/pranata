import { useRouteContext } from "@tanstack/react-router";
import { useGetPopulationStatus } from "@/api/generated/population/population";
import { can } from "@/lib/permissions";

/** `undefined` for a User who may not write, and until the API has said so. */
function useLocked(): boolean | undefined {
	const { session } = useRouteContext({ from: "/admin" });
	const mayWrite =
		session.resident_data !== "off" && can(session, "resident.write");
	const status = useGetPopulationStatus({ query: { enabled: mayWrite } });
	return mayWrite ? status.data?.locked : undefined;
}

/**
 * Whether the User may change residents' data freely now: with the Permission,
 * and until the first data is locked (D-71).
 */
export const useCanChange = (): boolean => useLocked() === false;

/** Whether the User may record events and moves: once it is locked (D-80). */
export const useCanRecord = (): boolean => useLocked() === true;
