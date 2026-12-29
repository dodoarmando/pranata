import { useRouterState } from "@tanstack/react-router";
import { type ReactNode, useMemo, useState } from "react";
import { placeOf, visibleNav } from "@/admin/nav";
import { NOT_FOUND_TITLE } from "@/admin/not-found";
import { AdminSidebar } from "@/admin/sidebar";
import { menuStartsOpen } from "@/admin/sidebar-state";
import { SudoProvider } from "@/admin/sudo";
import { TopBar } from "@/admin/top-bar";
import { useVillageColour } from "@/admin/village-mark";
import type { SessionInfo } from "@/api/generated/model";
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar";
import { TooltipProvider } from "@/components/ui/tooltip";

// The screens the menu does not lead to.
const OTHER_TITLES: Record<string, string> = {
	"/admin": "Beranda",
	"/admin/akun": "Keamanan akun",
};

// First in the tab order, so a keyboard user need not pass the whole menu.
// It moves the focus itself: following the address would load the route again.
function SkipLink() {
	return (
		// biome-ignore lint/a11y/useValidAnchor: it does go to its address, only without a route load.
		<a
			href="#konten"
			className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-primary focus:px-3 focus:py-2 focus:text-sm focus:text-primary-foreground"
			onClick={(event) => {
				event.preventDefault();
				document.getElementById("konten")?.focus();
			}}
		>
			Langsung ke konten
		</a>
	);
}

export function AdminLayout({
	session,
	children,
}: Readonly<{
	session: SessionInfo;
	children: ReactNode;
}>) {
	const {
		user,
		resident_data: residentData,
		population_locked: populationLocked,
	} = session;
	useVillageColour();
	const pathname = useRouterState({
		select: (s) => s.location.pathname.replace(/\/+$/, ""),
	});
	// Every admin screen is a child of the /admin route, so a match that ends
	// at /admin itself is an address no screen answers (the admin 404).
	const notFound = useRouterState({
		select: (s) => s.matches.at(-1)?.routeId === "/admin",
	});
	const [startsOpen] = useState(() => menuStartsOpen(document.cookie));
	const groups = useMemo(
		() => visibleNav(user.permissions, residentData, populationLocked),
		[user.permissions, residentData, populationLocked],
	);

	return (
		<SudoProvider>
			<TooltipProvider>
				<SidebarProvider defaultOpen={startsOpen}>
					<SkipLink />
					<AdminSidebar groups={groups} pathname={pathname} user={user} />
					<SidebarInset className="min-w-0">
						<TopBar
							place={notFound ? null : placeOf(groups, pathname)}
							pathname={pathname}
							title={
								notFound
									? NOT_FOUND_TITLE
									: (OTHER_TITLES[pathname] ?? NOT_FOUND_TITLE)
							}
						/>
						<main
							id="konten"
							tabIndex={-1}
							className="flex flex-1 flex-col p-4 outline-none md:p-6"
						>
							{children}
						</main>
					</SidebarInset>
				</SidebarProvider>
			</TooltipProvider>
		</SudoProvider>
	);
}
