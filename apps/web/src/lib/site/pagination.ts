const PAGE_PARAM = /^[1-9]\d{0,3}$/;

// The `halaman` parameter: 1 to 9999, else page 1.
export function pageParam(value: string | undefined): number {
	return value !== undefined && PAGE_PARAM.test(value) ? Number(value) : 1;
}

// The page numbers to link: the first, the last and the current page with
// its neighbours, with "gap" where pages are left out.
export function pageLinks(
	current: number,
	total: number,
	perPage: number,
): (number | "gap")[] {
	const pages = Math.ceil(total / perPage);
	// A page past the end lists the last pages, as the last one would.
	const at = Math.min(current, pages);
	const shown = [...new Set([1, at - 1, at, at + 1, pages])].filter(
		(page) => page >= 1 && page <= pages,
	);
	shown.sort((a, b) => a - b);
	const out: (number | "gap")[] = [];
	for (const page of shown) {
		const last = out.at(-1);
		if (typeof last === "number" && page - last > 1) out.push("gap");
		out.push(page);
	}
	return out;
}

// The address of one page of a list: the list's own parameters, as its
// loader read them (never the location, so a cached page carries no
// visitor's words), with `halaman` set (absent for page 1).
export function pageHref(
	path: string,
	query: Record<string, string>,
	page: number,
): string {
	const params = new URLSearchParams(query);
	params.delete("halaman");
	if (page > 1) params.set("halaman", String(page));
	const search = params.toString();
	return search ? `${path}?${search}` : path;
}
