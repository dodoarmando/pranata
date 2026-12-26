import {
	createFileRoute,
	Outlet,
	redirect,
	useLocation,
} from "@tanstack/react-router";
import { AdminLayout } from "@/admin/layout";
import { AdminRouteError } from "@/admin/route-error";
import { Toaster } from "@/components/ui/sonner";
import { AppQueryProvider } from "@/lib/query-client-provider";

const SETUP_PATH = "/admin/siapkan";

function isSetupPath(pathname: string): boolean {
	return pathname.replace(/\/+$/, "") === SETUP_PATH;
}

// The session cookie is HttpOnly and the CSRF token comes from /api/auth/me,
// so the admin app checks the session in the browser before every screen.
export const Route = createFileRoute("/admin")({
	beforeLoad: async ({ location }) => {
		// Imported here so the session module stays out of the entry chunk.
		const { loadSession } = await import("@/admin/session");
		const session = await loadSession();
		if (!session) {
			throw redirect({ to: "/masuk", search: { ke: location.href } });
		}
		// D-02: until the Village exists, the Setup Wizard is the only screen.
		const onSetup = isSetupPath(location.pathname);
		if (session.setup_required && !onSetup) {
			throw redirect({ to: "/admin/siapkan", replace: true });
		}
		if (!session.setup_required && onSetup) {
			throw redirect({ to: "/admin", replace: true });
		}
		return { session };
	},
	component: AdminShell,
	// The session check failed: the admin's own screen, not the public site's.
	errorComponent: AdminRouteError,
});

function AdminShell() {
	const { session } = Route.useRouteContext();
	const { pathname } = useLocation();
	// The toaster lives here, above both layouts, so a toast raised on the
	// wizard survives the move to the dashboard.
	return (
		<AppQueryProvider>
			{isSetupPath(pathname) ? (
				<Outlet />
			) : (
				<AdminLayout user={session.user} residentData={session.resident_data}>
					<Outlet />
				</AdminLayout>
			)}
			{/* Clear of the headings above and of the save bar below. */}
			<Toaster
				position="bottom-right"
				offset={{ bottom: "5rem", right: "1.5rem" }}
				mobileOffset={{ bottom: "7.5rem" }}
			/>
		</AppQueryProvider>
	);
}
