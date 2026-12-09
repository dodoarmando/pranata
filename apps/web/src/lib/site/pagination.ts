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
