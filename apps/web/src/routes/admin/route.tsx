import {
	createFileRoute,
	Outlet,
	redirect,
	useLocation,
} from "@tanstack/react-router";
import { AdminLayout } from "@/admin/layout";
import { loadSession } from "@/admin/session";
import { Toaster } from "@/components/ui/sonner";
import { AppQueryProvider } from "@/lib/query-client-provider";

const SETUP_PATH = "/admin/siapkan";

function isSetupPath(pathname: string): boolean {
	return pathname.replace(/\/+$/, "") === SETUP_PATH;
}

// Admin is a client-rendered app: the session cookie is HttpOnly and the CSRF
// token comes from /api/auth/me, so nothing here can be rendered on the server.
export const Route = createFileRoute("/admin")({
	ssr: false,
	beforeLoad: async ({ location }) => {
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
				<AdminLayout user={session.user}>
					<Outlet />
				</AdminLayout>
			)}
			<Toaster position="top-center" />
		</AppQueryProvider>
	);
}
