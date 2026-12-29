import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type DataColumn, DataTable } from "@/admin/data-table";
import { sexLetter, useToday } from "@/admin/population/facts";
import { Choice, SearchBar } from "@/admin/population/filters";
import { Results } from "@/admin/population/results";
import { staySearch, useSearch } from "@/admin/population/search-store";
import type { StayDetail } from "@/api/generated/model";
import {
	getListStaysUrl,
	listStays,
} from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { formatTypedDate } from "@/lib/typed-date";

// Older ones are found by name.
const YEARS_SHOWN = 20;

/** Who stays or stayed in the Village without being a Resident (D-83). */
export function StayList() {
	const { asked } = useSearch(staySearch);
	const stays = useQuery({
		queryKey: [getListStaysUrl(), asked],
		queryFn: ({ signal }) => listStays(asked, { signal }),
		placeholderData: keepPreviousData,
	});
	return (
		<>
			<SearchBar
				store={staySearch}
				found={stays}
				noun="orang"
				label="Cari nama"
			>
				<StayFilters />
			</SearchBar>
			<Results
				store={staySearch}
				query={stays}
				noun="orang"
				nothingYet="Belum ada penduduk sementara yang dicatat."
				byName
			>
				{({ stays: rows }) => (
					<DataTable rows={rows} rowKey={({ id }) => id} columns={COLUMNS} />
				)}
			</Results>
		</>
	);
}

function StayFilters() {
	const { filter } = useSearch(staySearch);
	const thisYear = Number(useToday().slice(0, 4));
	return (
		<>
			<Choice
				label="Tahun datang"
				value={filter.year}
				options={Array.from({ length: YEARS_SHOWN }, (_, before) => ({
					value: thisYear - before,
					label: String(thisYear - before),
				}))}
				onChange={(year) =>
					staySearch.choose({ year: year ? Number(year) : undefined })
				}
			/>
			<Label className="gap-2.5 self-end sm:h-9">
				<Checkbox
					checked={filter.still_here ?? false}
					onCheckedChange={(on) =>
						staySearch.choose({ still_here: on || undefined })
					}
				/>
				Masih di sini
			</Label>
		</>
	);
}

/** "Dibatalkan", for a stay that should not have been recorded. */
export function StayMark({ stay }: Readonly<{ stay: StayDetail }>) {
	return stay.voided ? <Badge variant="secondary">Dibatalkan</Badge> : null;
}

const COLUMNS: DataColumn<StayDetail>[] = [
	{
		header: "Nama",
		cell: (stay) => (
			<span className="flex flex-wrap items-center gap-x-2 gap-y-1">
				<Link
					to="/admin/kependudukan/sementara/$id"
					params={{ id: stay.id }}
					// On a phone the whole row is the link.
					className="font-medium whitespace-normal underline-offset-4 wrap-anywhere hover:underline max-md:after:absolute max-md:after:inset-0"
				>
					{stay.name}
				</Link>
				<StayMark stay={stay} />
			</span>
		),
	},
	{ header: "L/P", cell: ({ sex }) => sexLetter(sex) },
	{
		header: "Datang",
		labelled: true,
		cell: ({ arrived_on }) => (
			<span className="tabular-nums">{formatTypedDate(arrived_on)}</span>
		),
	},
	{
		header: "Pergi",
		labelled: true,
		cell: ({ left_on, voided }) =>
			left_on ? (
				<span className="tabular-nums">{formatTypedDate(left_on)}</span>
			) : voided ? null : (
				"masih di sini"
			),
	},
	{
		header: "Di rumah",
		labelled: true,
		cell: ({ host_name }) => (
			<span className="whitespace-normal wrap-anywhere">{host_name}</span>
		),
	},
];
