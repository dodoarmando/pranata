import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type DataColumn, DataTable } from "@/admin/data-table";
import {
	CHANGE_LABELS,
	marksOf,
	moversOf,
	namesOf,
	PLACE_IS,
} from "@/admin/population/change-words";
import { PlaceName } from "@/admin/population/facts";
import { Choice } from "@/admin/population/filters";
import { monthName } from "@/admin/population/months";
import { Results } from "@/admin/population/results";
import { changeSearch, useSearch } from "@/admin/population/search-store";
import type { ChangeDetail, ChangeKind } from "@/api/generated/model";
import {
	getListChangesUrl,
	listChanges,
	useListMonths,
} from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { formatTypedDate } from "@/lib/typed-date";

const KINDS = Object.entries(CHANGE_LABELS).map(([value, label]) => ({
	value,
	label,
}));

/** Every event and move since the lock, the latest date first (D-73, D-80). */
export function EventList() {
	const { asked, filter } = useSearch(changeSearch);
	const months = useListMonths();
	const changes = useQuery({
		queryKey: [getListChangesUrl(), asked],
		queryFn: ({ signal }) => listChanges(asked, { signal }),
		placeholderData: keepPreviousData,
	});
	return (
		<>
			<div className="grid max-w-xl gap-x-4 gap-y-3 sm:grid-cols-2">
				<Choice
					label="Jenis"
					value={filter.kind}
					options={KINDS}
					onChange={(kind) =>
						changeSearch.choose({ kind: kind as ChangeKind | undefined })
					}
				/>
				<Choice
					label="Bulan"
					value={filter.month}
					options={(months.data ?? []).map(({ month }) => ({
						value: month,
						label: monthName(month),
					}))}
					onChange={(month) => changeSearch.choose({ month })}
				/>
			</div>
			<Results
				store={changeSearch}
				query={changes}
				noun="catatan"
				nothingYet="Belum ada peristiwa atau perpindahan yang dicatat."
			>
				{({ changes: rows }) => <ChangeTable rows={rows} />}
			</Results>
		</>
	);
}

/** Recorded changes, one a row, by those they happened to. */
export function ChangeTable({
	rows,
}: Readonly<{ rows: readonly ChangeDetail[] }>) {
	const columns: DataColumn<ChangeDetail>[] = [
		{
			header: "Nama",
			cell: (change) => (
				<Link
					to="/admin/kependudukan/peristiwa/$id"
					params={{ id: change.id }}
					// On a phone the whole row is the link.
					className="font-medium whitespace-normal underline-offset-4 wrap-anywhere hover:underline max-md:after:absolute max-md:after:inset-0"
				>
					{namesOf(moversOf(change))}
				</Link>
			),
		},
		{
			header: "Perubahan",
			cell: (change) => (
				<span className="flex flex-wrap items-center gap-x-2 gap-y-1">
					{CHANGE_LABELS[change.kind]}
					<ChangeMarks change={change} />
				</span>
			),
		},
		{
			header: "Tanggal",
			cell: ({ happened_on }) => (
				<span className="tabular-nums">{formatTypedDate(happened_on)}</span>
			),
		},
		{
			header: "Tempat",
			cell: (change) => {
				const place = placeOf(change);
				return place ? (
					<span className="whitespace-normal wrap-anywhere">{place}</span>
				) : null;
			},
		},
	];
	return <DataTable rows={rows} rowKey={({ id }) => id} columns={columns} />;
}

/** "Koreksi pencatatan", "Dibatalkan" */
export function ChangeMarks({
	change,
}: Readonly<{ change: Parameters<typeof marksOf>[0] }>) {
	return marksOf(change).map((mark) => (
		<Badge key={mark} variant="secondary">
			{mark}
		</Badge>
	));
}

/** Where they went, came from, died, or live since. */
function placeOf({ kind, place, people, families }: ChangeDetail) {
	if (place) return `${PLACE_IS[kind]}${place}`;
	if (kind !== "birth" && kind !== "move" && kind !== "regroup") return null;
	const [first] = moversOf({ kind, people });
	const now = families.find(({ family }) => family.id === first?.after.family);
	if (!now?.place_after) return null;
	return (
		<>
			{PLACE_IS[kind]}
			<PlaceName place={now.place_after} />
		</>
	);
}
