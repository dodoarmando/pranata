import { keepPreviousData } from "@tanstack/react-query";
import {
	Link,
	useNavigate,
	useRouteContext,
	useSearch,
} from "@tanstack/react-router";
import { EllipsisIcon, PlusIcon } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import {
	ACTION_LABELS,
	type ExtraActions,
	isTransition,
	type Transition,
	useContentActions,
} from "@/admin/content/content-actions";
import { StatusBadge } from "@/admin/content/status-badge";
import { useTimeZone } from "@/admin/content/use-time-zone";
import type { AdminPath } from "@/admin/nav";
import { useListContent } from "@/api/generated/content/content";
import type {
	ContentKind,
	ContentSummary,
	ListContentParams,
	StatusCounts,
} from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
	availableActions,
	formatDay,
	KIND_LABELS,
	STATUS_LABELS,
} from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";

const PAGE_SIZE = 20;
const SEARCH_DELAY_MS = 300;

export interface ContentColumn {
	header: string;
	// `link` wraps the cell's text in the link to the item's screen.
	cell: (
		item: ContentSummary,
		helpers: { link: (children: ReactNode) => ReactNode; timeZone: string },
	) => ReactNode;
}

// Where a row stands among the items the list shows. `complete` is true when
// they are every item of the request: no filter or search cut the list and it
// fits one page, so an order saved from it names them all.
export interface RowPlace {
	index: number;
	items: ContentSummary[];
	complete: boolean;
}

export interface ContentTab {
	value: string;
	label: string;
	// Added to the list request while the tab is open.
	params: Pick<ListContentParams, "status" | "effect" | "when">;
	// Absent when the counts by status say nothing about the tab.
	count?: (counts: StatusCounts) => number;
}

const DEFAULT_TABS: ContentTab[] = [
	{
		value: "all",
		label: "Semua",
		params: {},
		count: (c) => c.draft + c.submitted + c.published,
	},
	{
		value: "draft",
		label: STATUS_LABELS.draft,
		params: { status: "draft" },
		count: (c) => c.draft,
	},
	{
		value: "submitted",
		label: STATUS_LABELS.submitted,
		params: { status: "submitted" },
		count: (c) => c.submitted,
	},
	{
		value: "published",
		label: STATUS_LABELS.published,
		params: { status: "published" },
		count: (c) => c.published,
	},
];

// The columns every list repeats.
export const statusColumn: ContentColumn = {
	header: "Status",
	cell: (item) => <StatusBadge status={item.status} />,
};

export const firstPublishedColumn: ContentColumn = {
	header: "Terbit pertama",
	cell: (item, { timeZone }) =>
		item.first_published_at
			? formatDay(item.first_published_at, timeZone)
			: "—",
};

// The title as a link, with a second line under it (the author by default).
export function titleColumn(
	under: (item: ContentSummary) => ReactNode = (item) =>
		item.author.display_name,
): ContentColumn {
	return {
		header: "Judul",
		cell: (item, { link }) => (
			<div className="grid min-w-0 gap-0.5">
				<span className="font-medium">{link(item.title)}</span>
				<span className="text-xs text-muted-foreground">{under(item)}</span>
			</div>
		),
	};
}

// The list every content kind shows: tabs with counts, a title search, a
// table with a row menu, and a pager.
export function ContentListScreen({
	kind,
	title,
	description,
	newLabel,
	newTo,
	onNew,
	columns,
	tabs = DEFAULT_TABS,
	rowTo,
	onOpen,
	extras,
	params,
	toolbar,
	rowEnd,
	card,
}: Readonly<{
	kind: ContentKind;
	title: string;
	description: string;
	newLabel: string;
	// Where "new" leads: a route (`newTo`) or, for a kind edited in a dialog,
	// a callback that opens it (`onNew`).
	newTo?: AdminPath;
	onNew?: () => void;
	columns: ContentColumn[];
	tabs?: ContentTab[];
	// Where a row leads, or `onOpen` for a kind edited in a dialog (a `card`
	// layout needs `rowTo`).
	rowTo?: (id: string) => string;
	onOpen?: (item: ContentSummary) => void;
	extras?: ExtraActions;
	// Added to the list request, for a filter of one kind (a Page's menu).
	params?: Pick<ListContentParams, "menu" | "year">;
	// Controls beside the title search.
	toolbar?: ReactNode;
	// Shown before the row menu, for what only one kind does to a row.
	rowEnd?: (item: ContentSummary, place: RowPlace) => ReactNode;
	// Shows the items as a grid of cards instead of a table. `menu` is the
	// row menu, for the card to place.
	card?: (
		item: ContentSummary,
		helpers: { menu: ReactNode; to: string },
	) => ReactNode;
}>) {
	const timeZone = useTimeZone();
	const navigate = useNavigate();
	// The address alone says which tab is open, so a link or Back changes it.
	const { tab: wanted } = useSearch({ strict: false }) as { tab?: string };
	const tab = tabs.find((t) => t.value === wanted) ?? tabs[0];
	const tabValue = tab?.value ?? "";
	const [search, setSearch] = useState("");
	const [q, setQ] = useState("");
	const [page, setPage] = useState(1);

	useEffect(() => {
		const timer = setTimeout(() => {
			setQ(search.trim());
			setPage(1);
		}, SEARCH_DELAY_MS);
		return () => clearTimeout(timer);
	}, [search]);

	// Another tab or a changed filter starts again at the first page. Set while
	// rendering, not in an effect, so the old page number is never asked for.
	const listKey = JSON.stringify([tabValue, params ?? {}]);
	const [shownKey, setShownKey] = useState(listKey);
	if (shownKey !== listKey) {
		setShownKey(listKey);
		setPage(1);
	}

	const list = useListContent(
		{ kind, ...tab?.params, ...params, ...(q && { q }), page },
		{ query: { placeholderData: keepPreviousData } },
	);
	const actions = useContentActions({});
	const noun = KIND_LABELS[kind].toLowerCase();

	return (
		<div className="mx-auto flex max-w-5xl flex-col gap-4">
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div className="grid gap-1">
					<h2 className="text-2xl font-semibold">{title}</h2>
					<p className="text-xs/relaxed text-muted-foreground">{description}</p>
				</div>
				{newTo ? (
					<Button render={<Link to={newTo} />}>
						<PlusIcon data-icon="inline-start" />
						{newLabel}
					</Button>
				) : (
					<Button type="button" onClick={onNew}>
						<PlusIcon data-icon="inline-start" />
						{newLabel}
					</Button>
				)}
			</div>

			<Tabs
				value={tabValue}
				onValueChange={(value) =>
					void navigate({
						to: ".",
						search: (previous) => ({ ...previous, tab: String(value) }),
						replace: true,
					})
				}
			>
				<TabsList className="max-w-full overflow-x-auto">
					{tabs.map((t) => (
						<TabsTrigger key={t.value} value={t.value}>
							{t.label}
							{list.data && t.count ? ` (${t.count(list.data.counts)})` : ""}
						</TabsTrigger>
					))}
				</TabsList>
				<div className="flex flex-wrap items-center gap-2">
					<Input
						type="search"
						aria-label="Cari judul"
						placeholder="Cari judul"
						autoComplete="off"
						className="max-w-xs"
						value={search}
						onChange={(event) => setSearch(event.target.value)}
					/>
					{toolbar}
				</div>
				<TabsContent value={tabValue} className="flex flex-col gap-3">
					{list.isError && !list.data ? (
						<p role="alert" className="text-destructive">
							{messageFor(list.error.messageCode)}
						</p>
					) : !list.data ? (
						<Skeleton className="h-64 w-full" />
					) : list.data.items.length === 0 ? (
						<p className="py-8 text-center text-xs/relaxed text-muted-foreground">
							{q ? `Tidak ada ${noun} dengan judul itu.` : `Belum ada ${noun}.`}
						</p>
					) : card ? (
						<ul className="grid grid-cols-2 gap-3 md:grid-cols-3 lg:grid-cols-4">
							{list.data.items.map((item) => (
								<li key={item.id} className="min-w-0">
									{card(item, {
										to: rowTo?.(item.id) ?? "",
										menu: (
											<RowMenu
												item={item}
												to={rowTo?.(item.id)}
												onOpen={onOpen}
												busy={actions.busy}
												onTransition={(move) =>
													void actions.transition(move, item)
												}
												onDelete={() => actions.askDelete(item)}
												extras={extras?.actionsFor(item) ?? []}
											/>
										),
									})}
								</li>
							))}
						</ul>
					) : (
						<Table>
							<TableHeader>
								<TableRow>
									{columns.map((column) => (
										<TableHead key={column.header}>{column.header}</TableHead>
									))}
									<TableHead className="w-10">
										<span className="sr-only">Tindakan</span>
									</TableHead>
								</TableRow>
							</TableHeader>
							<TableBody>
								{list.data.items.map((item, index) => (
									<TableRow key={item.id}>
										{columns.map((column) => (
											<TableCell key={column.header}>
												{column.cell(item, {
													timeZone,
													link: (children) =>
														onOpen ? (
															<Button
																type="button"
																variant="link"
																className="h-auto justify-start p-0 text-left font-medium text-foreground whitespace-normal"
																onClick={() => onOpen(item)}
															>
																{children}
															</Button>
														) : (
															<Link
																to={rowTo?.(item.id) ?? ""}
																className="hover:underline"
															>
																{children}
															</Link>
														),
												})}
											</TableCell>
										))}
										<TableCell className="whitespace-nowrap text-right">
											{rowEnd?.(item, {
												index,
												items: list.data.items,
												complete:
													!q &&
													!tab?.params.status &&
													!tab?.params.effect &&
													!tab?.params.when &&
													list.data.items.length === list.data.total,
											})}
											<RowMenu
												item={item}
												to={rowTo?.(item.id)}
												onOpen={onOpen}
												busy={actions.busy}
												onTransition={(move) =>
													void actions.transition(move, item)
												}
												onDelete={() => actions.askDelete(item)}
												extras={extras?.actionsFor(item) ?? []}
											/>
										</TableCell>
									</TableRow>
								))}
							</TableBody>
						</Table>
					)}

					{list.data ? (
						<Pager
							total={list.data.total}
							noun={noun}
							page={page}
							onPage={setPage}
						/>
					) : null}
				</TabsContent>
			</Tabs>
			{actions.dialog}
			{extras?.dialog}
		</div>
	);
}

function Pager({
	total,
	noun,
	page,
	onPage,
}: Readonly<{
	total: number;
	noun: string;
	page: number;
	onPage: (page: number) => void;
}>) {
	const pages = Math.max(1, Math.ceil(total / PAGE_SIZE));
	return (
		<div className="flex items-center justify-between gap-3 text-xs/relaxed text-muted-foreground">
			<p>
				{total} {noun}.
			</p>
			{pages > 1 ? (
				<div className="flex items-center gap-2">
					<Button
						type="button"
						variant="outline"
						size="sm"
						disabled={page <= 1}
						onClick={() => onPage(page - 1)}
					>
						Sebelumnya
					</Button>
					<span>
						Halaman {page} dari {pages}
					</span>
					<Button
						type="button"
						variant="outline"
						size="sm"
						disabled={page >= pages}
						onClick={() => onPage(page + 1)}
					>
						Berikutnya
					</Button>
				</div>
			) : null}
		</div>
	);
}

function RowMenu({
	item,
	to,
	onOpen,
	busy,
	onTransition,
	onDelete,
	extras,
}: Readonly<{
	item: ContentSummary;
	to?: string;
	onOpen?: (item: ContentSummary) => void;
	busy: boolean;
	onTransition: (move: Transition) => void;
	onDelete: () => void;
	extras: { label: string; run: () => void }[];
}>) {
	const { session } = useRouteContext({ from: "/admin" });
	const available = availableActions(
		{ status: item.status, author_id: item.author.id },
		session.user,
	);
	const moves = available.filter(isTransition);
	return (
		<DropdownMenu>
			<DropdownMenuTrigger
				render={
					<Button
						type="button"
						variant="ghost"
						size="icon"
						aria-label={`Menu ${item.title}`}
						disabled={busy}
					/>
				}
			>
				<EllipsisIcon aria-hidden="true" />
			</DropdownMenuTrigger>
			<DropdownMenuContent align="end">
				{onOpen ? (
					<DropdownMenuItem onClick={() => onOpen(item)}>
						{item.can_edit ? "Ubah" : "Lihat"}
					</DropdownMenuItem>
				) : (
					<DropdownMenuItem render={<Link to={to ?? ""} />}>
						{item.can_edit ? "Ubah" : "Lihat"}
					</DropdownMenuItem>
				)}
				{moves.map((action) => (
					<DropdownMenuItem key={action} onClick={() => onTransition(action)}>
						{ACTION_LABELS[action]}
					</DropdownMenuItem>
				))}
				{extras.map((extra) => (
					<DropdownMenuItem key={extra.label} onClick={extra.run}>
						{extra.label}
					</DropdownMenuItem>
				))}
				{available.includes("delete") ? (
					<>
						<DropdownMenuSeparator />
						<DropdownMenuItem variant="destructive" onClick={onDelete}>
							{ACTION_LABELS.delete}
						</DropdownMenuItem>
					</>
				) : null}
			</DropdownMenuContent>
		</DropdownMenu>
	);
}
