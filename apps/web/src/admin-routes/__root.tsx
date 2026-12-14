import { createRootRoute, Outlet } from "@tanstack/react-router";

// The admin app's root. The page around it is the static shell
// (src/admin-app/index.html), so there is no document to render here.
export const Route = createRootRoute({
	component: Outlet,
});
