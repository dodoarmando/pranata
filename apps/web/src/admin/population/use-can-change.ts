import { useRouteContext } from "@tanstack/react-router";
import { useGetPopulationStatus } from "@/api/generated/population/population";
import { can } from "@/lib/permissions";

/**
 * Whether the User may change residents' data now: with the Permission, and
 * until the first data is locked (D-71). False until the API has said so.
 */
export function useCanChange(): boolean {
	const { session } = useRouteContext({ from: "/admin" });
	const mayWrite =
		session.resident_data !== "off" && can(session, "resident.write");
	const status = useGetPopulationStatus({ query: { enabled: mayWrite } });
	return mayWrite && status.data?.locked === false;
}
