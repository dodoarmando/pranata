// The abbreviation of the Village's time zone. The API stores one of three
// zones (apps/api/src/region_codes.rs), so a table does, without Intl. Its own
// module: the public header and footer show it on every page, and a bundler
// keeps every export of a shared module that any chunk uses (D-08).
const ZONE_ABBREVIATIONS: Record<string, "WITA" | "WIT"> = {
	"Asia/Makassar": "WITA",
	"Asia/Jayapura": "WIT",
};

export function zoneAbbreviation(zone: string): "WIB" | "WITA" | "WIT" {
	return ZONE_ABBREVIATIONS[zone] ?? "WIB";
}
