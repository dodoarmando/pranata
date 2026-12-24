import { useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate } from "@tanstack/react-router";
import {
	ChevronsUpDownIcon,
	HouseIcon,
	LogOutIcon,
	ShieldCheckIcon,
} from "lucide-react";
import { Fragment, useEffect, useRef } from "react";
import { toast } from "sonner";
import type { VisibleGroup } from "@/admin/nav";
import { initials } from "@/admin/session";
import { useVillage, VillageMark } from "@/admin/village-mark";
import { useLogout } from "@/api/generated/auth/auth";
import type { CurrentUser } from "@/api/generated/model";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
	Sidebar,
	SidebarContent,
	SidebarFooter,
	SidebarGroup,
	SidebarGroupContent,
	SidebarGroupLabel,
	SidebarHeader,
	SidebarMenu,
	SidebarMenuButton,
	SidebarMenuItem,
	SidebarRail,
	SidebarSeparator,
	useSidebar,
} from "@/components/ui/sidebar";
import { setCsrfToken } from "@/lib/csrf";
import { messageFor } from "@/lib/errors";
import { clearUserDrafts } from "@/lib/local-draft";

// Whose admin this is, and the way back home.
function Brand({ onChosen }: Readonly<{ onChosen: () => void }>) {
	return (
		<SidebarMenu>
			<SidebarMenuItem>
				<SidebarMenuButton
					size="lg"
					render={<Link to="/admin" onClick={onChosen} />}
				>
					<VillageMark village={useVillage()} />
				</SidebarMenuButton>
			</SidebarMenuItem>
		</SidebarMenu>
	);
}

function UserMenu({
	user,
	onChosen,
}: Readonly<{ user: CurrentUser; onChosen: () => void }>) {
	const navigate = useNavigate();
	const queryClient = useQueryClient();
	const { isMobile, state } = useSidebar();
	const logout = useLogout({
		mutation: {
			onSuccess: () => {
				clearUserDrafts(user.id);
				setCsrfToken(null);
				queryClient.clear();
				void navigate({ to: "/masuk", search: {} });
			},
			onError: (error) => toast.error(messageFor(error.messageCode)),
		},
	});

	return (
		<DropdownMenu>
			<DropdownMenuTrigger
				render={
					<SidebarMenuButton
						size="lg"
						className="data-popup-open:bg-sidebar-accent"
					/>
				}
			>
				<span
					aria-hidden="true"
					className="grid size-8 shrink-0 place-items-center bg-muted font-medium"
				>
					{initials(user.display_name)}
				</span>
				<span className="grid flex-1 text-left leading-tight">
					<span className="truncate font-medium">{user.display_name}</span>
					<span className="truncate text-muted-foreground">
						{user.role.name}
					</span>
				</span>
				<ChevronsUpDownIcon className="ml-auto text-muted-foreground" />
			</DropdownMenuTrigger>
			<DropdownMenuContent
				side={!isMobile && state === "collapsed" ? "right" : "top"}
				align={!isMobile && state === "collapsed" ? "end" : "start"}
				className="min-w-56"
			>
				<DropdownMenuItem render={<Link to="/admin/akun" onClick={onChosen} />}>
					<ShieldCheckIcon />
					Keamanan akun
				</DropdownMenuItem>
				<DropdownMenuItem
					disabled={logout.isPending}
					onClick={() => logout.mutate()}
				>
					<LogOutIcon />
					Keluar
				</DropdownMenuItem>
			</DropdownMenuContent>
		</DropdownMenu>
	);
}

// The admin menu. On a desktop it shrinks to a rail of icons, each with its
// name in a tooltip; on a phone it is a sheet over the page, which closes
// once an item is chosen.
export function AdminSidebar({
	groups,
	pathname,
	user,
}: Readonly<{
	groups: VisibleGroup[];
	pathname: string;
	user: CurrentUser;
}>) {
	const { setOpenMobile } = useSidebar();
	const close = () => setOpenMobile(false);
	const content = useRef<HTMLDivElement>(null);

	// The menu is taller than a laptop's screen: bring the open screen's item
	// into view, for whoever arrives through a link.
	// biome-ignore lint/correctness/useExhaustiveDependencies: runs again for each screen.
	useEffect(() => {
		content.current
			?.querySelector("[data-active]")
			?.scrollIntoView({ block: "nearest" });
	}, [pathname]);

	return (
		<Sidebar collapsible="icon">
			<SidebarHeader>
				<Brand onChosen={close} />
			</SidebarHeader>
			<SidebarContent
				ref={content}
				className="[scrollbar-width:thin] group-data-[collapsible=icon]:overflow-auto group-data-[collapsible=icon]:[scrollbar-width:none]"
			>
				<nav aria-label="Menu admin">
					<SidebarGroup className="py-1">
						<SidebarMenu>
							<SidebarMenuItem>
								<SidebarMenuButton
									tooltip="Beranda"
									isActive={pathname === "/admin"}
									render={
										<Link
											to="/admin"
											activeOptions={{ exact: true }}
											onClick={close}
										/>
									}
								>
									<HouseIcon />
									<span>Beranda</span>
								</SidebarMenuButton>
							</SidebarMenuItem>
						</SidebarMenu>
					</SidebarGroup>
					{groups.map((group) => (
						<Fragment key={group.label}>
							{/* The rail has no room for labels: a line parts the groups. */}
							<SidebarSeparator className="my-1 hidden group-data-[collapsible=icon]:block" />
							<SidebarGroup className="py-1">
								<SidebarGroupLabel>{group.label}</SidebarGroupLabel>
								<SidebarGroupContent>
									<SidebarMenu>
										{group.items.map((item) => (
											<SidebarMenuItem key={item.to}>
												<SidebarMenuButton
													tooltip={item.label}
													isActive={
														pathname === item.to ||
														pathname.startsWith(`${item.to}/`)
													}
													render={<Link to={item.to} onClick={close} />}
												>
													<item.icon />
													<span>{item.label}</span>
												</SidebarMenuButton>
											</SidebarMenuItem>
										))}
									</SidebarMenu>
								</SidebarGroupContent>
							</SidebarGroup>
						</Fragment>
					))}
				</nav>
			</SidebarContent>
			<SidebarFooter>
				<SidebarMenu>
					<SidebarMenuItem>
						<UserMenu user={user} onChosen={close} />
					</SidebarMenuItem>
				</SidebarMenu>
			</SidebarFooter>
			<SidebarRail />
		</Sidebar>
	);
}
