import { useEffect } from "react";

// Admin pages set their title here rather than in the route's `head`, so the
// titles stay out of the entry chunk every public page loads (D-08).
export function useDocumentTitle(title: string): void {
	useEffect(() => {
		document.title = `${title} · Admin Pranata`;
	}, [title]);
}
