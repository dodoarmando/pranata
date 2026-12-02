import { useQuery } from "@tanstack/react-query";
import {
	getGetPublicVillageQueryKey,
	getPublicVillage,
} from "@/api/generated/public/public";

const FALLBACK_TIME_ZONE = "Asia/Jakarta";

// The Village's time zone, the one dates on the admin screens are read in.
export function useTimeZone(): string {
	// Not the generated hook: the public home shares that module, and a hook
	// used here would pull react-query into the public bundle.
	const village = useQuery({
		queryKey: getGetPublicVillageQueryKey(),
		queryFn: ({ signal }) => getPublicVillage({ signal }),
	});
	return village.data?.time_zone ?? FALLBACK_TIME_ZONE;
}
