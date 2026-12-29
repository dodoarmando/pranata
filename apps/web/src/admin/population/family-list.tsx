import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import type { DataColumn } from "@/admin/data-table";
import { DataTable } from "@/admin/data-table";
import { FormBar } from "@/admin/page";
import { PlaceName } from "@/admin/population/facts";
import { FamilyFilters, SearchBar } from "@/admin/population/filters";
import { MoveDialog } from "@/admin/population/move-dialog";
import { Results } from "@/admin/population/results";
import { NumberText } from "@/admin/population/reveal";
import { familySearch, useSearch } from "@/admin/population/search-store";
import { useCanRecord } from "@/admin/population/use-can-change";
import type { FamilyRow } from "@/api/generated/model";
import {
	getSearchFamiliesUrl,
	searchFamilies,
} from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { useIsMobile } from "@/hooks/use-mobile";
import { formatCount } from "@/lib/format-count";

// The most that the API moves in one change.
const MOVED_MAX = 100;

/** Finding a Family by any of its people, or all that a filter describes. */
export function FamilyList() {
	const { asked } = useSearch(familySearch);
	const canRecord = useCanRecord();
	// Also those on another page, or found by another search.
	const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
	const [moving, setMoving] = useState(false);
	const choose = (ids: readonly string[], on: boolean) =>
		setChosen((all) => {
			const next = new Set(all);
			for (const id of ids) {
				if (on) next.add(id);
				else next.delete(id);
			}
			return next;
		});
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
				{({ families: rows }) =>
					canRecord ? (
						<>
							<Label className="mb-3 w-fit gap-2.5">
								<Checkbox
									checked={rows.every(({ id }) => chosen.has(id))}
									onCheckedChange={(on) =>
										choose(
											rows.map(({ id }) => id),
											on,
										)
									}
								/>
								Pilih semua di halaman ini
							</Label>
							<FamilyTable
								rows={rows}
								withPlace
								select={({ id, head_name }) => (
									<Checkbox
										aria-label={`Pilih ${head_name ?? "keluarga tanpa kepala"}`}
										checked={chosen.has(id)}
										onCheckedChange={(on) => choose([id], on)}
									/>
								)}
							/>
						</>
					) : (
						<FamilyTable rows={rows} withPlace />
					)
				}
			</Results>
			{canRecord && chosen.size > 0 ? (
				<FormBar>
					<p role="status" className="mr-2 text-sm/relaxed">
						{formatCount(chosen.size)} keluarga dipilih
					</p>
					<Button
						type="button"
						disabled={chosen.size > MOVED_MAX}
						onClick={() => setMoving(true)}
					>
						Pindah RT
					</Button>
					<Button
						type="button"
						variant="outline"
						onClick={() => setChosen(new Set())}
					>
						Batal pilih
					</Button>
					{chosen.size > MOVED_MAX ? (
						<p role="alert" className="text-sm/relaxed text-destructive">
							Paling banyak {MOVED_MAX} keluarga sekali pindah.
						</p>
					) : null}
				</FormBar>
			) : null}
			<MoveDialog
				ids={moving ? [...chosen] : null}
				onClose={() => setMoving(false)}
				onMoved={() => setChosen(new Set())}
			/>
		</>
	);
}

/** Families, one a row; `withPlace` where they are not all of one RT. */
export function FamilyTable({
	rows,
	withPlace = false,
	select,
}: Readonly<{
	rows: readonly FamilyRow[];
	withPlace?: boolean;
	select?: (family: FamilyRow) => ReactNode;
}>) {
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
		<DataTable
			rows={rows}
			rowKey={(family) => family.id}
			columns={columns}
			select={select}
		/>
	);
}
