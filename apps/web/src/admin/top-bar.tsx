import { Link } from "@tanstack/react-router";
import { ExternalLinkIcon } from "lucide-react";
import type { Place } from "@/admin/nav";
import {
	Breadcrumb,
	BreadcrumbItem,
	BreadcrumbLink,
	BreadcrumbList,
	BreadcrumbPage,
	BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { ButtonLink } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { SidebarTrigger } from "@/components/ui/sidebar";

// What a screen inside an item of the menu does.
function insideTitle(pathname: string): string {
	if (pathname.endsWith("/baru")) return "Baru";
	if (pathname.endsWith("/impor")) return "Impor";
	if (/\/data-awal\/rt\/[^/]+$/.test(pathname)) return "RT";
	if (/\/peristiwa\/[a-z]+$/.test(pathname)) return "Catat";
	return /\/(penduduk|keluarga|peristiwa|rekap|sementara)\/[^/]+$/.test(
		pathname,
	)
		? "Rincian"
		: "Ubah";
}

// Where the screen is and the way back up: group, item, and for a screen
// inside an item, what it does. Phones leave the group out.
function Trail({
	place,
	pathname,
	title,
}: Readonly<{ place: Place | null; pathname: string; title: string }>) {
	if (!place) {
		return (
			<BreadcrumbItem>
				<BreadcrumbPage>{title}</BreadcrumbPage>
			</BreadcrumbItem>
		);
	}
	const { group, item, inside } = place;
	return (
		<>
			<BreadcrumbItem className="hidden md:inline-flex">{group}</BreadcrumbItem>
			<BreadcrumbSeparator className="hidden md:block" />
			<BreadcrumbItem>
				{inside ? (
					<BreadcrumbLink render={<Link to={item.to} />}>
						{item.label}
					</BreadcrumbLink>
				) : (
					<BreadcrumbPage>{item.label}</BreadcrumbPage>
				)}
			</BreadcrumbItem>
			{inside ? (
				<>
					<BreadcrumbSeparator />
					<BreadcrumbItem>
						<BreadcrumbPage>{insideTitle(pathname)}</BreadcrumbPage>
					</BreadcrumbItem>
				</>
			) : null}
		</>
	);
}

// The bar over every admin screen: the menu button, the breadcrumb, and the
// page of the public site that shows what this screen edits.
export function TopBar({
	place,
	pathname,
	title,
}: Readonly<{
	place: Place | null;
	pathname: string;
	// Names a screen the menu does not lead to.
	title: string;
}>) {
	return (
		<header className="sticky top-0 z-10 flex h-12 shrink-0 items-center gap-2 border-b bg-background px-4">
			<SidebarTrigger aria-label="Buka atau tutup menu" className="-ml-1.5" />
			<Separator
				orientation="vertical"
				className="mr-1 h-4 data-[orientation=vertical]:self-center"
			/>
			<Breadcrumb className="min-w-0 flex-1">
				<BreadcrumbList className="flex-nowrap whitespace-nowrap">
					<Trail place={place} pathname={pathname} title={title} />
				</BreadcrumbList>
			</Breadcrumb>
			<ButtonLink
				href={place?.item.site ?? "/"}
				target="_blank"
				rel="noopener"
				variant="ghost"
				size="sm"
			>
				<ExternalLinkIcon aria-hidden="true" />
				<span className="max-sm:sr-only">Lihat situs</span>
			</ButtonLink>
		</header>
	);
}
