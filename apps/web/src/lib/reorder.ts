/** A copy of `items` with the item at `from` moved to `to`; a copy unchanged when either is out of range. */
export function move<T>(items: readonly T[], from: number, to: number): T[] {
	const next = [...items];
	const inRange = (index: number) =>
		Number.isInteger(index) && index >= 0 && index < items.length;
	if (!inRange(from) || !inRange(to) || from === to) return next;
	const [item] = next.splice(from, 1);
	next.splice(to, 0, item as T);
	return next;
}
