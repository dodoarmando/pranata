import { useQuery } from "@tanstack/react-query";
import {
	getGetPublicVillageQueryKey,
	getPublicVillage,
} from "@/api/generated/public/public";

const FALLBACK_TIME_ZONE = "Asia/Jakarta";

// The Village's time zone, or null while it is still being read. A form that
// turns times into inputs and back waits for it; anything else uses
// `useTimeZone`.
export function useVillageTimeZone(): string | null {
	// Not the generated hook: the public home shares that module, and a hook
	// used here would pull react-query into the public bundle.
	const village = useQuery({
		queryKey: getGetPublicVillageQueryKey(),
		queryFn: ({ signal }) => getPublicVillage({ signal }),
	});
	if (village.data) return village.data.time_zone;
	return village.isError ? FALLBACK_TIME_ZONE : null;
}

// The Village's time zone, the one dates on the admin screens are read in.
export function useTimeZone(): string {
	return useVillageTimeZone() ?? FALLBACK_TIME_ZONE;
}
