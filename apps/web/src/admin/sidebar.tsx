import { useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate } from "@tanstack/react-router";
import {
	ChevronsUpDownIcon,
	HouseIcon,
	LogOutIcon,
	ShieldCheckIcon,
} from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { leadsTo, placeOf, type VisibleGroup } from "@/admin/nav";
import { forgetPopulation } from "@/admin/population/forget";
import { initials } from "@/admin/session";
import { leaveForm } from "@/admin/unsaved-guard";
import { useVillage, VillageMark } from "@/admin/village-mark";
import { useLogout } from "@/api/generated/auth/auth";
import type { CurrentUser } from "@/api/generated/model";
import {
	Accordion,
	AccordionContent,
	AccordionItem,
	AccordionTrigger,
} from "@/components/ui/accordion";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuGroup,
	DropdownMenuItem,
	DropdownMenuLabel,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
	Sidebar,
	SidebarContent,
	SidebarFooter,
	SidebarHeader,
	SidebarMenu,
	SidebarMenuButton,
	SidebarMenuItem,
	SidebarRail,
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
				forgetPopulation();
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
					className="grid size-8 shrink-0 place-items-center rounded-full bg-primary text-xs font-semibold text-primary-foreground"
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
					onClick={() => leaveForm(() => logout.mutate())}
				>
					<LogOutIcon />
					Keluar
				</DropdownMenuItem>
			</DropdownMenuContent>
		</DropdownMenu>
	);
}

// The groups as an accordion: opening one folds the one before it, so the
// whole menu stays on one screen. The group of the open screen unfolds by
// itself, also for whoever arrives through a link.
function GroupAccordion({
	groups,
	pathname,
	onChosen,
}: Readonly<{
	groups: VisibleGroup[];
	pathname: string;
	onChosen: () => void;
}>) {
	const current = placeOf(groups, pathname)?.group;
	// On the home screen the group staff write in most, which comes first.
	const [open, setOpen] = useState(current ?? groups[0]?.label);
	useEffect(() => {
		if (current) setOpen(current);
	}, [current]);

	return (
		<Accordion
			value={open ? [open] : []}
			onValueChange={(value: string[]) => setOpen(value[0])}
			className="gap-0.5"
		>
			{groups.map((group) => (
				<AccordionItem key={group.label} value={group.label}>
					<AccordionTrigger
						header={<div />}
						data-sidebar="menu-button"
						data-current={group.label === current ? "" : undefined}
						className="h-10 px-2.5 hover:bg-sidebar-accent hover:text-sidebar-accent-foreground data-current:text-sidebar-accent-foreground"
					>
						<group.icon aria-hidden="true" />
						{group.label}
					</AccordionTrigger>
					<AccordionContent className="pt-0.5 pb-2">
						{/* The line ties the items to their group's icon. */}
						<SidebarMenu className="ml-[1.1rem] w-auto border-l pl-2.5">
							{group.items.map((item) => (
								<SidebarMenuItem key={item.to}>
									<SidebarMenuButton
										isActive={leadsTo(item, pathname)}
										className="font-normal text-sidebar-foreground/85 data-active:font-semibold"
										render={
											<Link
												to={item.to}
												aria-current={pathname === item.to ? "page" : undefined}
												onClick={onChosen}
											/>
										}
									>
										<span>{item.label}</span>
									</SidebarMenuButton>
								</SidebarMenuItem>
							))}
						</SidebarMenu>
					</AccordionContent>
				</AccordionItem>
			))}
		</Accordion>
	);
}

// Minimised, the menu is a rail with one icon per group, which opens the
// group's items beside it.
function GroupRail({
	groups,
	pathname,
}: Readonly<{ groups: VisibleGroup[]; pathname: string }>) {
	const current = placeOf(groups, pathname)?.group;
	return (
		<SidebarMenu className="gap-1">
			{groups.map((group) => (
				<SidebarMenuItem key={group.label}>
					<DropdownMenu>
						<DropdownMenuTrigger
							title={group.label}
							render={
								<SidebarMenuButton
									isActive={group.label === current}
									className="data-popup-open:bg-sidebar-accent"
								/>
							}
						>
							<group.icon aria-hidden="true" />
							<span className="sr-only">{group.label}</span>
						</DropdownMenuTrigger>
						<DropdownMenuContent
							side="right"
							align="start"
							sideOffset={10}
							className="w-auto min-w-56"
						>
							<DropdownMenuGroup>
								<DropdownMenuLabel>{group.label}</DropdownMenuLabel>
								{group.items.map((item) => (
									<DropdownMenuItem
										key={item.to}
										className="data-current:bg-accent data-current:font-medium"
										data-current={leadsTo(item, pathname) ? "" : undefined}
										render={
											<Link
												to={item.to}
												aria-current={pathname === item.to ? "page" : undefined}
											/>
										}
									>
										<item.icon />
										{item.label}
									</DropdownMenuItem>
								))}
							</DropdownMenuGroup>
						</DropdownMenuContent>
					</DropdownMenu>
				</SidebarMenuItem>
			))}
		</SidebarMenu>
	);
}

// The admin menu: an accordion of groups. On a desktop it shrinks to a rail of
// icons; on a phone it is a sheet over the page, which closes once an item is
// chosen.
export function AdminSidebar({
	groups,
	pathname,
	user,
}: Readonly<{
	groups: VisibleGroup[];
	pathname: string;
	user: CurrentUser;
}>) {
	const { isMobile, setOpenMobile, state } = useSidebar();
	const close = () => setOpenMobile(false);
	const rail = !isMobile && state === "collapsed";

	return (
		<Sidebar collapsible="icon">
			<SidebarHeader className="border-b">
				<Brand onChosen={close} />
			</SidebarHeader>
			<SidebarContent className="[scrollbar-width:thin]">
				<nav aria-label="Menu admin" className="grid gap-0.5 p-2">
					<SidebarMenu>
						<SidebarMenuItem>
							<SidebarMenuButton
								tooltip="Beranda"
								isActive={pathname === "/admin"}
								className="h-10 px-2.5"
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
					{rail ? (
						<GroupRail groups={groups} pathname={pathname} />
					) : (
						<GroupAccordion
							groups={groups}
							pathname={pathname}
							onChosen={close}
						/>
					)}
				</nav>
			</SidebarContent>
			<SidebarFooter className="border-t">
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
