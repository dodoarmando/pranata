import { Link, type LinkProps, useNavigate } from "@tanstack/react-router";
import {
	ChevronRightIcon,
	CircleCheckIcon,
	PlusIcon,
	SearchIcon,
} from "lucide-react";
import { type ReactNode, useId } from "react";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { type AdminPath, iconOf } from "@/admin/nav";
import { AdminPage, PageError } from "@/admin/page";
import { monthName, monthPath } from "@/admin/population/months";
import { checkCounts } from "@/admin/population/progress-table";
import { familySearch, peopleSearch } from "@/admin/population/search-store";
import { useGetDashboard } from "@/api/generated/dashboard/dashboard";
import type {
	ContentKind,
	CurrentUser,
	Dashboard,
	EndingAnnouncement,
	IncompleteItem,
	Progress,
	ResidentData,
	VillageCard,
	Waiting,
	WelcomeWarning,
} from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { Button, ButtonLink } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { auditSentence } from "@/lib/audit-labels";
import { formatAuditTime, MONTHS } from "@/lib/audit-time";
import { KIND_LABELS } from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";
import { formatCount } from "@/lib/format-count";
import { pickVariant } from "@/lib/media";
import {
	hamletLabel,
	headTitle,
	regencyLabel,
	rtLabel,
} from "@/lib/region-labels";
import { cn } from "@/lib/utils";

const LOGO_WIDTH = 96;

// The list of each kind, which a waiting item opens on its "Diajukan" tab.
const LIST_PATHS = {
	news_post: "/admin/situs/berita",
	announcement: "/admin/situs/pengumuman",
	event: "/admin/situs/agenda",
	page: "/admin/situs/halaman",
	album: "/admin/situs/galeri",
	important_contact: "/admin/situs/kontak",
	transparency_document: "/admin/situs/dokumen",
} as const satisfies Record<ContentKind, AdminPath>;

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

// What staff do most, one tap from the first screen: writing, and looking a
// person up, which they also do on a phone.
function Shortcuts({
	writes,
	findsPeople,
}: Readonly<{ writes: boolean; findsPeople: boolean }>) {
	return (
		<>
			{writes ? <WriteShortcuts /> : null}
			{findsPeople ? (
				<ButtonLink
					variant={writes ? "outline" : "default"}
					render={<Link to="/admin/kependudukan/penduduk" />}
				>
					<SearchIcon data-icon="inline-start" />
					Cari penduduk
				</ButtonLink>
			) : null}
		</>
	);
}

function WriteShortcuts() {
	return (
		<>
			<ButtonLink render={<Link to="/admin/situs/berita/baru" />}>
				<PlusIcon data-icon="inline-start" />
				Tulis berita
			</ButtonLink>
			<ButtonLink
				variant="outline"
				render={<Link to="/admin/situs/pengumuman/baru" />}
			>
				<PlusIcon data-icon="inline-start" />
				Buat pengumuman
			</ButtonLink>
			<ButtonLink
				variant="outline"
				render={<Link to="/admin/situs/agenda/baru" />}
			>
				<PlusIcon data-icon="inline-start" />
				Tambah agenda
			</ButtonLink>
		</>
	);
}

// A titled box of the dashboard. `aside` goes at the end of its title's row.
function Panel({
	title,
	aside,
	children,
}: Readonly<{ title: string; aside?: ReactNode; children: ReactNode }>) {
	const id = useId();
	return (
		<section aria-labelledby={id}>
			<Card className="gap-0 py-0">
				<div className="flex items-center justify-between gap-4 border-b px-4 py-3">
					<h2 id={id} className="text-base font-medium">
						{title}
					</h2>
					{aside}
				</div>
				{children}
			</Card>
		</section>
	);
}

const COVERS_THE_ROW =
	"font-medium wrap-anywhere outline-none after:absolute after:inset-0 focus-visible:after:ring-1 focus-visible:after:ring-ring focus-visible:after:ring-inset";

// One thing to act on. The whole row opens the screen where it is done, and
// carries that screen's icon.
function Todo({
	screen,
	link,
	title,
	detail,
	badge,
	onOpen,
}: Readonly<{
	screen: AdminPath;
	// Where the row leads, when that is not the screen itself.
	link?: Pick<LinkProps, "to" | "params" | "search">;
	// For a filter that no address may hold: the row is a button, as a link
	// opened in another tab would come without it.
	onOpen?: () => void;
	title: string;
	detail: string;
	badge?: string;
}>) {
	const Icon = iconOf(screen);
	const navigate = useNavigate();
	return (
		<li className="relative flex items-center gap-3 px-4 py-3 has-[a:hover,button:hover]:bg-muted/60">
			<Icon aria-hidden="true" className="size-4 shrink-0 text-warning" />
			<div className="grid min-w-0 flex-1 gap-0.5">
				{onOpen ? (
					<Button
						type="button"
						variant="link"
						className={cn(
							COVERS_THE_ROW,
							"static h-auto justify-start p-0 text-left text-[length:inherit] leading-[inherit] whitespace-normal text-inherit no-underline! focus-visible:border-transparent focus-visible:ring-0",
						)}
						onClick={() => {
							onOpen();
							void navigate({ to: screen });
						}}
					>
						{title}
					</Button>
				) : (
					<Link {...(link ?? { to: screen })} className={COVERS_THE_ROW}>
						{title}
					</Link>
				)}
				<span className="text-muted-foreground">{detail}</span>
			</div>
			{badge ? <Badge variant="secondary">{badge}</Badge> : null}
			<ChevronRightIcon
				aria-hidden="true"
				className="size-4 shrink-0 text-muted-foreground"
			/>
		</li>
	);
}

function IncompleteTodo({
	item,
	term,
}: Readonly<{ item: IncompleteItem; term: string }>) {
	switch (item.code) {
		case "logo_missing":
			return (
				<Todo
					screen="/admin/desa/pengaturan"
					title="Logo desa belum diunggah"
					detail="Lengkapi di Pengaturan desa"
				/>
			);
		case "missions_missing":
			return (
				<Todo
					screen="/admin/desa/profil"
					title="Misi belum diisi"
					detail="Lengkapi di Profil desa"
				/>
			);
		case "hamlet_head_missing":
			return (
				<Todo
					screen="/admin/desa/perangkat"
					title={`${headTitle(term)} ${item.hamlet ?? ""} belum tercatat`}
					detail="Catat di Perangkat desa"
				/>
			);
		case "village_head_missing":
			return (
				<Todo
					screen="/admin/desa/perangkat"
					title="Kepala Desa belum tercatat"
					detail="Catat di Perangkat desa"
				/>
			);
		case "office_location_missing":
			return (
				<Todo
					screen="/admin/desa/peta"
					title="Lokasi kantor desa belum ditandai"
					detail="Lengkapi di Peta"
				/>
			);
	}
}

const WELCOME_REASONS: Record<WelcomeWarning, string> = {
	head_tenure_ended: "Masa jabatan penanda tangannya sudah berakhir",
	no_village_head: "Belum ada Kepala Desa yang menandatanganinya",
};

function EndingTodo({ item }: Readonly<{ item: EndingAnnouncement }>) {
	return (
		<Todo
			screen="/admin/situs/pengumuman"
			link={{ to: "/admin/situs/pengumuman/$id", params: { id: item.id } }}
			title={item.title}
			detail={`Pengumuman berakhir ${formatEndDay(item.ends_on)}`}
			badge={item.days_left === 0 ? "Hari ini" : `${item.days_left} hari lagi`}
		/>
	);
}

// Everything that waits for the User, in one list. The API leaves out what
// the User's Permissions do not cover, and so does this: no list at all for
// a User nothing can wait for.
function Todos({
	data,
	publishes,
}: Readonly<{ data: Dashboard; publishes: boolean }>) {
	const pending = data.pending_content?.by_kind ?? [];
	const incomplete = data.incomplete_village ?? [];
	// Only a publisher can extend one that is live.
	const ending = publishes ? (data.ending_announcements ?? []) : [];
	if (!data.pending_content && !data.incomplete_village && !ending.length) {
		return null;
	}
	const count =
		pending.length +
		incomplete.length +
		ending.length +
		(data.welcome_warning ? 1 : 0);
	return (
		<Panel title="Perlu ditindak">
			{count === 0 ? (
				<p className="flex items-center gap-3 px-4 py-3 text-muted-foreground">
					<CircleCheckIcon aria-hidden="true" className="size-4 shrink-0" />
					Tidak ada yang menunggu.
				</p>
			) : (
				<ul className="divide-y">
					{pending.map(({ kind, count: waiting }) => (
						<Todo
							key={kind}
							screen={LIST_PATHS[kind]}
							link={{ to: LIST_PATHS[kind], search: { tab: "submitted" } }}
							title={`${waiting} ${KIND_LABELS[kind].toLowerCase()}`}
							detail="Diajukan, menunggu terbit"
						/>
					))}
					{data.welcome_warning ? (
						<Todo
							screen="/admin/situs/sambutan"
							title="Sambutan Kepala Desa perlu diperbarui"
							detail={WELCOME_REASONS[data.welcome_warning]}
						/>
					) : null}
					{ending.map((item) => (
						<EndingTodo key={item.id} item={item} />
					))}
					{incomplete.map((item) => (
						<IncompleteTodo
							key={`${item.code}-${item.hamlet ?? ""}`}
							item={item}
							term={data.village?.hamlet_term ?? ""}
						/>
					))}
				</ul>
			)}
		</Panel>
	);
}

// The RTs still to be checked, as many as fit beside the rest.
const RTS_SHOWN = 6;

// How far the first data is (D-84), until the Baseline is locked.
function InitialData({
	progress,
	term,
}: Readonly<{ progress: Progress; term: string }>) {
	const { rts } = progress;
	// Without a Family there is nothing to check (D-78).
	const open = rts.filter((rt) => rt.families > 0 && !rt.checked_at);
	const { filled, changed } = checkCounts(rts);
	const more = open.length - RTS_SHOWN;
	return (
		<Panel
			title="Data awal penduduk"
			aside={
				<Link
					to="/admin/kependudukan/data-awal"
					className="underline-offset-4 hover:underline"
				>
					Lihat semua RT
				</Link>
			}
		>
			{rts.length === 0 ? (
				<p className="px-4 py-3 text-muted-foreground">
					Isi RW dan RT di menu Wilayah dulu
				</p>
			) : filled === 0 ? (
				<p className="px-4 py-3 text-muted-foreground">
					Belum ada keluarga yang dicatat.
				</p>
			) : open.length === 0 ? (
				<p className="flex items-center gap-3 px-4 py-3 text-muted-foreground">
					<CircleCheckIcon aria-hidden="true" className="size-4 shrink-0" />
					Semua RT yang berisi sudah diperiksa
					{changed > 0 ? `, ${changed} berubah sejak diperiksa` : null}.
				</p>
			) : (
				<ul className="divide-y">
					{open.slice(0, RTS_SHOWN).map(({ place, families }) => (
						<Todo
							key={place.rt_id}
							screen="/admin/kependudukan/data-awal"
							link={{
								to: "/admin/kependudukan/data-awal/rt/$rtId",
								params: { rtId: place.rt_id },
							}}
							title={rtLabel(place, term)}
							detail={`${hamletLabel(term, place.hamlet)} · ${families} KK terisi, belum diperiksa`}
						/>
					))}
					{more > 0 ? (
						<li className="px-4 py-3 text-muted-foreground">
							Dan {more} RT lain yang belum diperiksa.
						</li>
					) : null}
				</ul>
			)}
		</Panel>
	);
}

// The months that wait, the earliest first: nothing can be done with a later
// one before it.
const MONTHS_SHOWN = 6;

// What waits once the Baseline is locked (D-84).
function PopulationTodos({
	waiting: { months, without_nik, without_card_number },
}: Readonly<{ waiting: Waiting }>) {
	const more = months.length - MONTHS_SHOWN;
	return (
		<Panel
			title="Data penduduk"
			aside={
				<Link
					to="/admin/kependudukan/rekap"
					className="underline-offset-4 hover:underline"
				>
					Lihat rekap bulanan
				</Link>
			}
		>
			{months.length + without_nik + without_card_number === 0 ? (
				<p className="flex items-center gap-3 px-4 py-3 text-muted-foreground">
					<CircleCheckIcon aria-hidden="true" className="size-4 shrink-0" />
					Tidak ada yang menunggu.
				</p>
			) : (
				<ul className="divide-y">
					{months.slice(0, MONTHS_SHOWN).map((month) => (
						<Todo
							key={month}
							screen="/admin/kependudukan/rekap"
							link={{
								to: "/admin/kependudukan/rekap/$month",
								params: { month: monthPath(month) },
							}}
							title={`Rekap ${monthName(month)}`}
							detail="Bulan sudah berakhir, laporannya belum ditandai terkirim"
						/>
					))}
					{more > 0 ? (
						<li className="px-4 py-3 text-muted-foreground">
							Dan {more} bulan sesudahnya.
						</li>
					) : null}
					{without_nik > 0 ? (
						<Todo
							screen="/admin/kependudukan/penduduk"
							onOpen={() => peopleSearch.only({ nik: "missing" })}
							title={`${formatCount(without_nik)} orang belum punya NIK`}
							detail="Lengkapi di data keluarganya"
						/>
					) : null}
					{without_card_number > 0 ? (
						<Todo
							screen="/admin/kependudukan/keluarga"
							onOpen={() => familySearch.only({ card_number_missing: true })}
							title={`${formatCount(without_card_number)} keluarga belum punya nomor KK`}
							detail="Lengkapi di data keluarganya"
						/>
					) : null}
				</ul>
			)}
		</Panel>
	);
}

function RecentChanges({
	rows,
	timeZone,
}: Readonly<{
	rows: NonNullable<Dashboard["recent_changes"]>;
	timeZone: string;
}>) {
	return (
		<Panel
			title="Perubahan terbaru"
			aside={
				<Link
					to="/admin/sistem/log-audit"
					className="underline-offset-4 hover:underline"
				>
					Lihat log audit
				</Link>
			}
		>
			{rows.length === 0 ? (
				<p className="px-4 py-3 text-muted-foreground">Belum ada perubahan.</p>
			) : (
				<ul className="divide-y">
					{rows.map((row) => (
						<li
							key={row.id}
							className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-0.5 px-4 py-3"
						>
							<span className="min-w-0 wrap-anywhere">
								<span className="font-medium">
									{row.actor?.display_name ?? "Sistem"}
								</span>{" "}
								{auditSentence(row)}
							</span>
							<time
								dateTime={row.at}
								className="shrink-0 text-muted-foreground"
							>
								{formatAuditTime(row.at, timeZone)}
							</time>
						</li>
					))}
				</ul>
			)}
		</Panel>
	);
}

function Facts({
	facts,
}: Readonly<{ facts: [label: string, value: ReactNode][] }>) {
	return (
		<dl className="grid gap-2">
			{facts.map(([label, value]) => (
				<div key={label} className="flex items-baseline justify-between gap-4">
					<dt className="shrink-0 text-muted-foreground">{label}</dt>
					<dd className="min-w-0 text-right wrap-anywhere">{value}</dd>
				</div>
			))}
		</dl>
	);
}

function VillageSummary({ village }: Readonly<{ village: VillageCard }>) {
	const logo = village.logo
		? pickVariant(village.logo.variants, LOGO_WIDTH)
		: undefined;
	return (
		<Card>
			<CardContent className="grid gap-4">
				<div className="flex items-center gap-3">
					{logo ? (
						<img
							src={logo.url}
							alt=""
							className="size-12 shrink-0 object-contain"
						/>
					) : null}
					<p className="min-w-0 text-base font-medium wrap-anywhere">
						Desa {village.name}
					</p>
				</div>
				<Facts
					facts={[
						["Kepala Desa", village.head_name ?? "Belum tercatat"],
						["Kecamatan", village.district],
						["Kabupaten/kota", regencyLabel(village.regency)],
						["Provinsi", village.province],
						["Kode desa", village.code],
					]}
				/>
			</CardContent>
		</Card>
	);
}

function MyContent({
	mine,
}: Readonly<{ mine: NonNullable<Dashboard["my_content"]> }>) {
	return (
		<Panel title="Konten saya">
			<CardContent className="py-4">
				<Facts
					facts={[
						["Draf", mine.draft],
						["Diajukan, menunggu terbit", mine.submitted],
					]}
				/>
			</CardContent>
		</Panel>
	);
}

function ActiveUsers({
	users,
}: Readonly<{ users: NonNullable<Dashboard["active_users"]> }>) {
	return (
		<Panel
			title="Pengguna"
			aside={
				<Link
					to="/admin/sistem/pengguna"
					className="underline-offset-4 hover:underline"
				>
					Kelola
				</Link>
			}
		>
			<CardContent className="py-4">
				<Facts facts={[["Aktif", `${users.active} dari ${users.total}`]]} />
			</CardContent>
		</Panel>
	);
}

/** The admin home: what waits for the signed-in User comes first (D-23). */
export function DashboardScreen({
	user,
	residentData,
}: Readonly<{ user: CurrentUser; residentData: ResidentData }>) {
	const timeZone = useTimeZone();
	const dashboard = useGetDashboard();
	const data = dashboard.data;
	const writes =
		user.permissions.includes("content.write") ||
		user.permissions.includes("content.publish");
	const findsPeople =
		residentData !== "off" && user.permissions.includes("resident.read");

	return (
		<AdminPage
			title={`Selamat datang, ${user.display_name}`}
			description={longDate(timeZone)}
			actions={<Shortcuts writes={writes} findsPeople={findsPeople} />}
		>
			{dashboard.isError ? (
				<PageError>{messageFor(dashboard.error.messageCode)}</PageError>
			) : null}
			{dashboard.isPending ? (
				<div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_20rem]">
					<Skeleton className="h-64" />
					<Skeleton className="h-40" />
				</div>
			) : null}
			{data ? (
				<div className="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_20rem]">
					<div className="grid gap-5">
						<Todos
							data={data}
							publishes={user.permissions.includes("content.publish")}
						/>
						{data.population ? (
							<InitialData
								progress={data.population}
								term={data.village?.hamlet_term ?? "Dusun"}
							/>
						) : null}
						{data.population_waiting ? (
							<PopulationTodos waiting={data.population_waiting} />
						) : null}
						{data.recent_changes ? (
							<RecentChanges rows={data.recent_changes} timeZone={timeZone} />
						) : null}
					</div>
					<div className="grid gap-5">
						{data.my_content ? <MyContent mine={data.my_content} /> : null}
						{data.village ? <VillageSummary village={data.village} /> : null}
						{data.active_users ? (
							<ActiveUsers users={data.active_users} />
						) : null}
					</div>
				</div>
			) : null}
		</AdminPage>
	);
}
