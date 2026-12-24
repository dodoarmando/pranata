import { Link } from "@tanstack/react-router";
import { TriangleAlertIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { useGetDashboard } from "@/api/generated/dashboard/dashboard";
import type {
	ContentKind,
	Dashboard,
	IncompleteItem,
	VillageCard,
} from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { actionLabel, objectLabel } from "@/lib/audit-labels";
import { formatAuditTime, MONTHS } from "@/lib/audit-time";
import { KIND_LABELS } from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";
import { regencyLabel } from "@/lib/region-labels";

const LOGO_WIDTH = 96;

// The list of each kind, which the pending card opens on its "Diajukan" tab.
const LIST_PATHS = {
	news_post: "/admin/situs/berita",
	announcement: "/admin/situs/pengumuman",
	event: "/admin/situs/agenda",
	page: "/admin/situs/halaman",
	album: "/admin/situs/galeri",
	important_contact: "/admin/situs/kontak",
	transparency_document: "/admin/situs/dokumen",
} as const satisfies Record<ContentKind, string>;

function longDate(timeZone: string): string {
	return new Intl.DateTimeFormat("id-ID", {
		timeZone,
		dateStyle: "full",
	}).format(new Date());
}

// "2 Des 2026" from the "2026-12-02" the API sends.
function formatEndDay(date: string): string {
	const [year = "", month = "1", day = "1"] = date.split("-");
	return `${Number(day)} ${MONTHS[Number(month) - 1]} ${year}`;
}

function VillageSummary({ village }: Readonly<{ village: VillageCard }>) {
	const logo = village.logo
		? pickVariant(village.logo.variants, LOGO_WIDTH)
		: undefined;
	return (
		<Card>
			<CardContent className="flex items-center gap-4">
				{logo ? (
					<img
						src={logo.url}
						alt=""
						className="size-14 shrink-0 rounded-lg object-contain"
					/>
				) : (
					<span
						aria-hidden="true"
						className="flex size-14 shrink-0 items-center justify-center rounded-lg bg-primary text-xl font-semibold text-primary-foreground"
					>
						{village.name.charAt(0).toUpperCase()}
					</span>
				)}
				<div className="grid min-w-0 gap-0.5">
					<p className="truncate font-semibold">{village.name}</p>
					<p className="text-xs/relaxed text-muted-foreground">
						Kec. {village.district}, {regencyLabel(village.regency)},{" "}
						{village.province}
					</p>
					<p className="text-xs/relaxed text-muted-foreground">
						Kode desa {village.code}
						{village.head_name ? ` · Kepala Desa ${village.head_name}` : ""}
					</p>
				</div>
			</CardContent>
		</Card>
	);
}

function PendingCard({
	pending,
}: Readonly<{ pending: NonNullable<Dashboard["pending_content"]> }>) {
	return (
		<Card>
			<CardHeader>
				<CardDescription>Konten menunggu terbit</CardDescription>
				<CardTitle className="text-3xl">{pending.total}</CardTitle>
			</CardHeader>
			<CardContent>
				{pending.by_kind.length === 0 ? (
					<p className="text-xs/relaxed text-muted-foreground">
						Tidak ada yang menunggu.
					</p>
				) : (
					<ul className="flex flex-wrap gap-x-2 gap-y-1 text-xs/relaxed">
						{pending.by_kind.map((entry, index) => (
							<li key={entry.kind}>
								<Link
									to={LIST_PATHS[entry.kind]}
									search={{ tab: "submitted" }}
									className="underline-offset-4 hover:underline"
								>
									{entry.count} {KIND_LABELS[entry.kind].toLowerCase()}
								</Link>
								{index < pending.by_kind.length - 1 ? " ·" : ""}
							</li>
						))}
					</ul>
				)}
			</CardContent>
		</Card>
	);
}

function MyContentCard({
	mine,
}: Readonly<{ mine: NonNullable<Dashboard["my_content"]> }>) {
	return (
		<Card>
			<CardHeader>
				<CardDescription>Konten saya</CardDescription>
				<CardTitle className="text-xl">
					{mine.draft} draf · {mine.submitted} diajukan
				</CardTitle>
			</CardHeader>
		</Card>
	);
}

type Target = {
	label: string;
	to:
		| "/admin/desa/pengaturan"
		| "/admin/desa/profil"
		| "/admin/desa/perangkat"
		| "/admin/desa/peta";
};

function incompleteTarget(item: IncompleteItem, term: string): Target {
	switch (item.code) {
		case "logo_missing":
			return {
				label: "Logo desa belum diunggah",
				to: "/admin/desa/pengaturan",
			};
		case "missions_missing":
			return { label: "Misi belum diisi", to: "/admin/desa/profil" };
		case "hamlet_head_missing":
			return {
				label: `Kepala ${term} ${item.hamlet ?? ""} belum tercatat`,
				to: "/admin/desa/perangkat",
			};
		case "village_head_missing":
			return {
				label: "Kepala Desa belum tercatat",
				to: "/admin/desa/perangkat",
			};
		case "office_location_missing":
			return {
				label: "Lokasi kantor desa belum ditandai di peta",
				to: "/admin/desa/peta",
			};
	}
}

function WarningLine({
	to,
	children,
}: Readonly<{ to: string; children: ReactNode }>) {
	return (
		<li className="flex items-start gap-2 text-xs/relaxed">
			<TriangleAlertIcon
				aria-hidden="true"
				className="mt-0.5 size-4 shrink-0 text-amber-600"
			/>
			<Link to={to} className="underline-offset-4 hover:underline">
				{children}
			</Link>
		</li>
	);
}

function IncompleteCard({
	items,
	term,
}: Readonly<{ items: IncompleteItem[]; term: string }>) {
	return (
		<Card>
			<CardHeader>
				<CardTitle>Data desa perlu dilengkapi</CardTitle>
			</CardHeader>
			<CardContent>
				<ul className="grid gap-2">
					{items.map((item) => {
						const target = incompleteTarget(item, term);
						return (
							<WarningLine
								key={`${item.code}-${item.hamlet ?? ""}`}
								to={target.to}
							>
								{target.label}
							</WarningLine>
						);
					})}
				</ul>
			</CardContent>
		</Card>
	);
}

function EndingCard({
	items,
}: Readonly<{ items: NonNullable<Dashboard["ending_announcements"]> }>) {
	return (
		<Card>
			<CardHeader>
				<CardTitle>Pengumuman segera berakhir</CardTitle>
			</CardHeader>
			<CardContent>
				<ul className="grid gap-3">
					{items.map((item) => (
						<li
							key={item.id}
							className="flex items-center gap-3 text-xs/relaxed"
						>
							<div className="grid min-w-0 flex-1 gap-0.5">
								<Link
									to="/admin/situs/pengumuman/$id"
									params={{ id: item.id }}
									className="truncate font-medium underline-offset-4 hover:underline"
								>
									{item.title}
								</Link>
								<span className="text-muted-foreground">
									Berakhir {formatEndDay(item.ends_on)}
								</span>
							</div>
							<Badge variant="secondary">{item.days_left} hari</Badge>
						</li>
					))}
				</ul>
			</CardContent>
		</Card>
	);
}

function WelcomeCard() {
	return (
		<Card>
			<CardContent>
				<ul>
					<WarningLine to="/admin/situs/sambutan">
						Sambutan Kepala Desa perlu diperbarui
					</WarningLine>
				</ul>
			</CardContent>
		</Card>
	);
}

function RecentCard({
	rows,
	timeZone,
}: Readonly<{
	rows: NonNullable<Dashboard["recent_changes"]>;
	timeZone: string;
}>) {
	return (
		<Card>
			<CardHeader>
				<CardTitle>Perubahan terbaru</CardTitle>
			</CardHeader>
			<CardContent className="grid gap-3">
				{rows.length === 0 ? (
					<p className="text-xs/relaxed text-muted-foreground">
						Belum ada perubahan.
					</p>
				) : (
					<ul className="grid gap-3">
						{rows.map((row) => (
							<li key={row.id} className="grid gap-0.5 text-xs/relaxed">
								<span>
									{row.actor?.display_name ?? "Sistem"}{" "}
									{actionLabel(row.action).toLowerCase()}{" "}
									{objectLabel(row.object_type).toLowerCase()}
								</span>
								<span className="text-xs text-muted-foreground">
									{formatAuditTime(row.at, timeZone)}
								</span>
							</li>
						))}
					</ul>
				)}
				<Link
					to="/admin/sistem/log-audit"
					className="text-xs/relaxed underline-offset-4 hover:underline"
				>
					Log audit
				</Link>
			</CardContent>
		</Card>
	);
}

function UsersCard({
	users,
}: Readonly<{ users: NonNullable<Dashboard["active_users"]> }>) {
	return (
		<Card>
			<CardHeader>
				<CardDescription>Pengguna aktif</CardDescription>
				<CardTitle className="text-3xl">{users.active}</CardTitle>
			</CardHeader>
			<CardContent>
				<p className="text-xs/relaxed text-muted-foreground">
					dari {users.total} pengguna
				</p>
			</CardContent>
		</Card>
	);
}

/** The admin home: what needs the signed-in User's attention (D-23). */
export function DashboardScreen({ name }: Readonly<{ name: string }>) {
	const timeZone = useTimeZone();
	const dashboard = useGetDashboard();
	const data = dashboard.data;
	const heading = (
		<div className="grid gap-1">
			<h1 className="text-xl font-medium tracking-tight">
				Selamat datang, {name}
			</h1>
			<p className="text-xs/relaxed text-muted-foreground">
				{longDate(timeZone)}
			</p>
		</div>
	);

	if (dashboard.isError) {
		return (
			<div className="mx-auto flex w-full max-w-6xl flex-col gap-4">
				{heading}
				<p role="alert" className="text-destructive">
					{messageFor(dashboard.error.messageCode)}
				</p>
			</div>
		);
	}
	if (!data) {
		return (
			<div className="mx-auto flex w-full max-w-6xl flex-col gap-4">
				{heading}
				<Skeleton className="h-24 w-full" />
				<Skeleton className="h-40 w-full" />
			</div>
		);
	}

	const incomplete = data.incomplete_village ?? [];
	const ending = data.ending_announcements ?? [];
	return (
		<div className="mx-auto flex w-full max-w-6xl flex-col gap-4">
			{heading}
			{data.village ? <VillageSummary village={data.village} /> : null}
			<div className="grid gap-4 md:grid-cols-2">
				{data.pending_content ? (
					<PendingCard pending={data.pending_content} />
				) : null}
				{data.my_content ? <MyContentCard mine={data.my_content} /> : null}
				{data.active_users ? <UsersCard users={data.active_users} /> : null}
				{data.welcome_warning ? <WelcomeCard /> : null}
				{incomplete.length > 0 && data.village ? (
					<IncompleteCard items={incomplete} term={data.village.hamlet_term} />
				) : null}
				{ending.length > 0 ? <EndingCard items={ending} /> : null}
				{data.recent_changes ? (
					<RecentCard rows={data.recent_changes} timeZone={timeZone} />
				) : null}
			</div>
		</div>
	);
}
