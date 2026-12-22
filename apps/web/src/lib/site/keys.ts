// React needs sibling keys to be unique: a repeated one logs a warning in
// development, and React may drop or duplicate items when it updates the list.
// Key text taken from data can repeat (two documents sharing one PDF, two
// missions that read the same, two positions with one title), so such a list
// renders through this. The first occurrence of a key keeps it; later ones get
// `~2`, `~3`, and so on. A list keyed by a slug, or unique by construction,
// keeps its own key and does not need this.
export function keyed<T>(
	items: readonly T[],
	keyOf: (item: T) => string,
): { key: string; item: T }[] {
	const seen = new Map<string, number>();
	return items.map((item) => {
		const base = keyOf(item);
		const count = (seen.get(base) ?? 0) + 1;
		seen.set(base, count);
		return { key: count === 1 ? base : `${base}~${count}`, item };
	});
}
