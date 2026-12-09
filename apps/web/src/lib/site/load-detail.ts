import { notFound, redirect } from "@tanstack/react-router";
import { ApiError } from "@/api/fetcher";

type Detail =
	| "/berita/$slug"
	| "/pengumuman/$slug"
	| "/agenda/$slug"
	| "/galeri/$slug"
	| "/halaman/$slug";

// A public detail loader's lookup (D-25): the item, a 301 to its new Slug when
// the address is an old one, a 404 page for an unknown address. Any other
// error propagates, so the HTML cache can serve a stale copy.
export async function loadDetail<T>(
	lookup: () => Promise<
		{ result: "found"; item: T } | { result: "moved"; slug: string }
	>,
	to: Detail,
): Promise<T> {
	try {
		const answer = await lookup();
		if (answer.result === "moved") {
			// `as never`: the router's types only know the routes that exist so
			// far; the agenda, gallery and page detail routes come later.
			throw redirect({
				to,
				params: { slug: answer.slug },
				statusCode: 301,
			} as never);
		}
		return answer.item;
	} catch (error) {
		if (error instanceof ApiError && error.status === 404) throw notFound();
		throw error;
	}
}
