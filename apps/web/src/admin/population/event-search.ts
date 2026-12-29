// What the address of a form for an event or a move may hold: whom it starts
// with, by their ids and never by a name (D-70).

export interface EventSearch {
	keluarga?: string;
	warga?: string;
}

const UUID = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

export function eventSearch(search: Record<string, unknown>): EventSearch {
	const id = (value: unknown) =>
		typeof value === "string" && UUID.test(value) ? value : undefined;
	// Named even when they are nothing: the router keeps what is left out.
	return { keluarga: id(search.keluarga), warga: id(search.warga) };
}
