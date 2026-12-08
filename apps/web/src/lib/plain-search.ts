import { stringifySearchWith } from "@tanstack/react-router";

// Search parameters stay plain strings both ways. The router's default
// turns `?halaman=2` into the number 2 and writes the string "2" as
// `%222%22`. Every route validates its own parameters as strings
// (siteSearch, tabSearch).
//
// parseSearchWith cannot do this: its query decoder turns digits and
// true/false into numbers and booleans before any parser runs. A repeated
// key keeps its last value.
export function parsePlainSearch(searchStr: string): Record<string, string> {
	return Object.fromEntries(new URLSearchParams(searchStr));
}

// Without a parser, string values are written as they are; only objects
// would go through JSON.stringify.
export const stringifyPlainSearch = stringifySearchWith(JSON.stringify);
