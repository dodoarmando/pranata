import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import type { DataColumn } from "@/admin/data-table";
import { DataTable } from "@/admin/data-table";
import { PlaceName } from "@/admin/population/facts";
import { FamilyFilters, SearchBar } from "@/admin/population/filters";
import { Results } from "@/admin/population/results";
import { NumberText } from "@/admin/population/reveal";
import { familySearch, useSearch } from "@/admin/population/search-store";
import type { FamilyRow } from "@/api/generated/model";
import {
	getSearchFamiliesUrl,
	searchFamilies,
} from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { useIsMobile } from "@/hooks/use-mobile";

/** Finding a Family by any of its people, or all that a filter describes. */
export function FamilyList() {
	const { asked } = useSearch(familySearch);
	const families = useQuery({
		queryKey: [getSearchFamiliesUrl(), asked],
		queryFn: ({ signal }) => searchFamilies(asked, { signal }),
		placeholderData: keepPreviousData,
	});
	return (
		<>
			<SearchBar store={familySearch} found={families} noun="keluarga">
				<FamilyFilters store={familySearch} />
			</SearchBar>
			<Results
				store={familySearch}
				query={families}
				noun="keluarga"
				nothingYet="Belum ada keluarga yang dicatat."
			>
				{({ families: rows }) => <FamilyTable rows={rows} withPlace />}
			</Results>
		</>
	);
}

/** Families, one a row; `withPlace` where they are not all of one RT. */
export function FamilyTable({
	rows,
	withPlace = false,
}: Readonly<{ rows: readonly FamilyRow[]; withPlace?: boolean }>) {
	const phone = useIsMobile();
	const place: DataColumn<FamilyRow> = {
		header: "RT",
		cell: (family) => (
			<span className="whitespace-normal">
				<PlaceName place={family.place} />
			</span>
		),
	};
	const columns: DataColumn<FamilyRow>[] = [
		{
			header: "Kepala keluarga",
			cell: (family) => (
				<span className="grid justify-items-start gap-0.5">
					<Link
						to="/admin/kependudukan/keluarga/$id"
						params={{ id: family.id }}
						// On a phone the whole row is the link.
						className="font-medium whitespace-normal underline-offset-4 wrap-anywhere hover:underline max-md:after:absolute max-md:after:inset-0"
					>
						{family.head_name ?? "Belum ada kepala keluarga"}
					</Link>
					{family.matched_member ? (
						<span className="whitespace-normal text-muted-foreground wrap-anywhere">
							Anggota: {family.matched_member}
						</span>
					) : null}
				</span>
			),
		},
		{
			header: "Alamat",
			cell: (family) =>
				family.address ? (
					<span className="whitespace-normal wrap-anywhere">
						{family.address}
					</span>
				) : null,
		},
		...(withPlace ? [place] : []),
		{
			header: "Nomor KK",
			labelled: true,
			// On a phone the masked digits would only take room.
			cell: (family) =>
				family.card_number_masked && !phone ? (
					<NumberText masked={family.card_number_masked} />
				) : null,
		},
		{ header: "Jiwa", labelled: true, cell: (family) => family.members },
		{
			header: "Pemeriksaan",
			cell: (family) =>
				family.changed_since_check ? (
					<Badge variant="warning">Berubah sejak diperiksa</Badge>
				) : null,
		},
	];
	return (
		<DataTable rows={rows} rowKey={(family) => family.id} columns={columns} />
	);
}
