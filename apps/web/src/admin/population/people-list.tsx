import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type DataColumn, DataTable } from "@/admin/data-table";
import {
	bornText,
	PlaceName,
	relationText,
	StateBadge,
	sexLetter,
	useToday,
} from "@/admin/population/facts";
import { PeopleFilters, SearchBar } from "@/admin/population/filters";
import { WithLists } from "@/admin/population/lists";
import { Results } from "@/admin/population/results";
import { NumberText } from "@/admin/population/reveal";
import { peopleSearch, useSearch } from "@/admin/population/search-store";
import type { PopulationLists, ResidentRow } from "@/api/generated/model";
import {
	getSearchResidentsUrl,
	searchResidents,
} from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { useIsMobile } from "@/hooks/use-mobile";

/** Finding one person among everyone, or everyone a filter describes (D-75). */
export function PeopleList() {
	const { asked } = useSearch(peopleSearch);
	const people = useQuery({
		queryKey: [getSearchResidentsUrl(), asked],
		queryFn: ({ signal }) => searchResidents(asked, { signal }),
		placeholderData: keepPreviousData,
	});
	return (
		<>
			<SearchBar store={peopleSearch} found={people} noun="orang">
				<WithLists>
					{(lists) => <PeopleFilters store={peopleSearch} lists={lists} />}
				</WithLists>
			</SearchBar>
			<Results
				store={peopleSearch}
				query={people}
				noun="orang"
				nothingYet="Belum ada penduduk yang dicatat."
			>
				{({ residents }) => (
					<WithLists>
						{(lists) => <PeopleTable rows={residents} lists={lists} />}
					</WithLists>
				)}
			</Results>
		</>
	);
}

function PeopleTable({
	rows,
	lists,
}: Readonly<{ rows: readonly ResidentRow[]; lists: PopulationLists }>) {
	const today = useToday();
	const phone = useIsMobile();
	const columns: DataColumn<ResidentRow>[] = [
		{
			header: "Nama",
			cell: (person) => (
				<span className="flex flex-wrap items-center gap-x-2 gap-y-1">
					<Link
						to="/admin/kependudukan/penduduk/$id"
						params={{ id: person.id }}
						// On a phone the whole row is the link.
						className="font-medium whitespace-normal underline-offset-4 wrap-anywhere hover:underline max-md:after:absolute max-md:after:inset-0"
					>
						{person.name}
					</Link>
					<StateBadge state={person.state} />
				</span>
			),
		},
		{ header: "L/P", cell: (person) => sexLetter(person.sex) },
		{
			header: "Tanggal lahir",
			cell: (person) =>
				person.birth_date ? bornText(person.birth_date, today) : null,
		},
		{
			header: "Hubungan",
			cell: (person) => (
				<span className="whitespace-normal wrap-anywhere">
					{relationText(person.relationship, person.family.head_name, lists)}
				</span>
			),
		},
		{
			header: "Tempat tinggal",
			cell: (person) => (
				<span className="whitespace-normal">
					<PlaceName place={person.family.place} />
				</span>
			),
		},
		{
			header: "NIK",
			labelled: true,
			// On a phone the masked digits would only take room.
			cell: (person) =>
				person.nik_masked && (!phone || person.nik_mismatch) ? (
					<span className="inline-flex flex-wrap items-center gap-x-2 gap-y-1">
						<NumberText masked={person.nik_masked} />
						{person.nik_mismatch ? (
							<Badge variant="warning">Tidak cocok</Badge>
						) : null}
					</span>
				) : null,
		},
	];
	return (
		<DataTable rows={rows} rowKey={(person) => person.id} columns={columns} />
	);
}
