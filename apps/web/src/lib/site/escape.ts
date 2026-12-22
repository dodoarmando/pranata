// What Escape closes on the public site. Whatever opens over the page registers
// while it is open, and one press closes the last to register.
const layers: (() => void)[] = [];

// Registers `close`; returns the function that takes it out again.
export function pushEscape(close: () => void): () => void {
	layers.push(close);
	return () => {
		const at = layers.indexOf(close);
		// -1 would take out the last layer, which belongs to someone else.
		if (at >= 0) layers.splice(at, 1);
	};
}

// The site layout's one listener. A modal <dialog> answers its own Escape, so
// nothing behind it closes.
export function listenForEscape(): () => void {
	const onKeyDown = (event: KeyboardEvent) => {
		if (event.key !== "Escape" || document.querySelector("dialog:modal"))
			return;
		layers.at(-1)?.();
	};
	document.addEventListener("keydown", onKeyDown);
	return () => document.removeEventListener("keydown", onKeyDown);
}
