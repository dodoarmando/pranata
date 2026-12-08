import { createFileRoute, notFound } from "@tanstack/react-router";
import { NotFound } from "@/components/site/not-found";
import { seoHead } from "@/lib/site/route-options";

// Any address no other route matches. Its loader throws notFound(), and this
// route's own notFoundComponent catches it: TanStack renders the not-found
// component in place of the route that is the boundary, so a boundary on the
// layout would drop the header and footer, while a boundary here keeps the
// page inside the layout. The router answers the render with 404.
export const Route = createFileRoute("/_site/$")({
	loader: () => {
		throw notFound();
	},
	head: seoHead,
	notFoundComponent: NotFound,
});
