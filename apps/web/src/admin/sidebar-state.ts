const MINIMISED = /(?:^|;\s*)sidebar_state=false(?:;|$)/;

// Whether the User left the menu open on this device. components/ui/sidebar.tsx
// writes the cookie on every toggle; without one the menu starts open.
export function menuStartsOpen(cookies: string): boolean {
	return !MINIMISED.test(cookies);
}
