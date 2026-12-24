import { type RefObject, useEffect, useRef } from "react";

// A row of links that scrolls sideways on a phone starts with the current one
// in view. Only the row moves: scrollIntoView could move the page as well.
export function useCurrentInView<T extends HTMLElement>(): RefObject<T | null> {
	const row = useRef<T>(null);
	useEffect(() => {
		const element = row.current;
		const current = element?.querySelector("[aria-current]");
		if (!element || !current) return;
		const from = element.getBoundingClientRect();
		const at = current.getBoundingClientRect();
		element.scrollLeft += at.left - from.left - (from.width - at.width) / 2;
	}, []);
	return row;
}
