import { useRouterState } from "@tanstack/react-router";
import { type ReactNode, useMemo, useState } from "react";
import { DashboardScreen } from "@/admin/dashboard";
import { placeOf, visibleNav } from "@/admin/nav";
import { NOT_FOUND_TITLE } from "@/admin/not-found";
import { AdminSidebar } from "@/admin/sidebar";
import { menuStartsOpen } from "@/admin/sidebar-state";
import { SudoProvider } from "@/admin/sudo";
import type { CurrentUser } from "@/api/generated/model";
import { Separator } from "@/components/ui/separator";
import {
	SidebarInset,
	SidebarProvider,
	SidebarTrigger,
} from "@/components/ui/sidebar";
import { TooltipProvider } from "@/components/ui/tooltip";

// The screens the menu does not lead to.
const OTHER_TITLES: Record<string, string> = {
	"/admin": "Beranda",
	"/admin/akun": "Keamanan akun",
};

export function AdminLayout({
	user,
	children,
}: Readonly<{ user: CurrentUser; children: ReactNode }>) {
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
		() => visibleNav(user.permissions),
		[user.permissions],
	);
	const title = notFound
		? NOT_FOUND_TITLE
		: (placeOf(groups, pathname)?.item.label ??
			OTHER_TITLES[pathname] ??
			NOT_FOUND_TITLE);

	return (
		<SudoProvider>
			<TooltipProvider>
				<SidebarProvider defaultOpen={startsOpen}>
					<AdminSidebar groups={groups} pathname={pathname} user={user} />
					<SidebarInset className="min-w-0">
						<header className="flex h-12 items-center gap-2 border-b px-4">
							<SidebarTrigger
								aria-label="Buka atau tutup menu"
								className="-ml-1.5"
							/>
							<Separator
								orientation="vertical"
								className="mr-1 h-4 data-[orientation=vertical]:self-center"
							/>
							<h1 className="text-xs/relaxed font-medium">{title}</h1>
						</header>
						<main id="konten" className="flex-1 p-4 md:p-6">
							{children}
						</main>
					</SidebarInset>
				</SidebarProvider>
			</TooltipProvider>
		</SudoProvider>
	);
}

export function AdminHome({ name }: Readonly<{ name: string }>) {
	return <DashboardScreen name={name} />;
}
