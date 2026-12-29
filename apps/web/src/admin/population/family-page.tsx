import { Link, useNavigate, useRouteContext } from "@tanstack/react-router";
import { PencilIcon, Trash2Icon } from "lucide-react";
import { useState } from "react";
import { type DataColumn, DataTable } from "@/admin/data-table";
import { errorMessage } from "@/admin/government/error-message";
import { RefreshFailed, RowMenu } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { DeleteDialog } from "@/admin/population/delete-dialog";
import { isActive } from "@/admin/population/event-draft";
import {
	bornText,
	Fact,
	Facts,
	headOf,
	PlaceName,
	StateBadge,
	sexLetter,
	useToday,
	wordsOf,
} from "@/admin/population/facts";
import { FamilyHistory } from "@/admin/population/family-history";
import { WithLists } from "@/admin/population/lists";
import { MoveDialog } from "@/admin/population/move-dialog";
import { RecordItems, RecordMenu } from "@/admin/population/record-menu";
import { NumberText, useReveal } from "@/admin/population/reveal";
import { familySearch } from "@/admin/population/search-store";
import { TransferDialog } from "@/admin/population/transfer-dialog";
import { useCanChange, useCanRecord } from "@/admin/population/use-can-change";
import type {
	FamilyDetail,
	MemberDetail,
	Place,
	PopulationLists,
} from "@/api/generated/model";
import {
	revealFamily,
	useGetFamily,
} from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { Button, ButtonLink } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";

const TIMEOUT_MS = 30_000;

/** "Keluarga Sutrisno", as the heading of the page alone (D-70). */
export function FamilyTitle({ id }: Readonly<{ id: string }>): string {
	const { data } = useGetFamily(id);
	if (!data) return "Data keluarga";
	const head = headOf(data);
	if (head) return `Keluarga ${head}`;
	return data.members.some(isActive)
		? "Keluarga tanpa kepala"
		: "Keluarga yang kosong";
}

/** What the User may do with it: events take the place of deleting it. */
export function FamilyActions({ id }: Readonly<{ id: string }>) {
	const { data } = useGetFamily(id);
	const canChange = useCanChange();
	const canRecord = useCanRecord();
	const [deleting, setDeleting] = useState(false);
	const [moving, setMoving] = useState(false);
	// Nobody is on it once the change that made it is voided.
	if (!data || !(canChange || canRecord) || data.members.length === 0) {
		return null;
	}
	const livedIn = data.members.some(isActive);
	return (
		<>
			{canChange ? (
				<Button
					type="button"
					variant="destructive"
					onClick={() => setDeleting(true)}
				>
					<Trash2Icon data-icon="inline-start" />
					Hapus keluarga
				</Button>
			) : null}
			<ButtonLink
				variant={canRecord ? "outline" : "default"}
				render={
					<Link to="/admin/kependudukan/keluarga/$id/ubah" params={{ id }} />
				}
			>
				<PencilIcon data-icon="inline-start" />
				Ubah
			</ButtonLink>
			<RecordMenu
				forms={
					livedIn
						? ["birth", "death", "arrival", "departure", "regroup"]
						: ["arrival"]
				}
				of={{ keluarga: id }}
			>
				{livedIn ? (
					<DropdownMenuItem onClick={() => setMoving(true)}>
						Pindah RT
					</DropdownMenuItem>
				) : null}
			</RecordMenu>
			<MoveDialog ids={moving ? [id] : null} onClose={() => setMoving(false)} />
			<DeleteDialog
				family={data}
				open={deleting}
				onClose={() => setDeleting(false)}
			/>
		</>
	);
}

/** One Family with its people, where every change to it starts (D-73). */
export function FamilyPage({ id }: Readonly<{ id: string }>) {
	const family = useGetFamily(id);
	if (!family.data) {
		return family.isError ? (
			<PageError>{errorMessage(family.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	return (
		<>
			{family.isRefetchError ? (
				<RefreshFailed onRetry={() => void family.refetch()} />
			) : null}
			<WithLists>
				{(lists) => <Family family={family.data} lists={lists} />}
			</WithLists>
		</>
	);
}

// The RT's own screen is part of Data awal. Once that is locked, Keluarga shows
// the same Families. A button there, not a link: which RT is kept in memory, so
// a link opened in another tab would show every Family.
function RtLink({ place }: Readonly<{ place: Place }>) {
	const { session } = useRouteContext({ from: "/admin" });
	const navigate = useNavigate();
	// Its two parts are blocks, which take no underline from it.
	const className = "underline underline-offset-4 *:underline";
	return session.population_locked ? (
		<Button
			type="button"
			variant="link"
			className={cn(
				className,
				"inline h-auto border-0 p-0 text-left text-[length:inherit] leading-[inherit] font-normal whitespace-normal text-inherit",
			)}
			onClick={() => {
				familySearch.only({
					hamlet_id: place.hamlet_id,
					...(place.rw_id && { rw_id: place.rw_id }),
					rt_id: place.rt_id,
				});
				void navigate({ to: "/admin/kependudukan/keluarga" });
			}}
		>
			<PlaceName place={place} />
		</Button>
	) : (
		<Link
			to="/admin/kependudukan/data-awal/rt/$rtId"
			params={{ rtId: place.rt_id }}
			className={className}
		>
			<PlaceName place={place} />
		</Link>
	);
}

function Family({
	family,
	lists,
}: Readonly<{ family: FamilyDetail; lists: PopulationLists }>) {
	const navigate = useNavigate();
	const canChange = useCanChange();
	const canRecord = useCanRecord();
	const { session } = useRouteContext({ from: "/admin" });
	const today = useToday();
	const [moving, setMoving] = useState<MemberDetail | null>(null);
	const { numbers, button } = useReveal({
		version: family.updated_at,
		ask: () =>
			revealFamily(family.id, { signal: AbortSignal.timeout(TIMEOUT_MS) }),
		hasNumbers:
			Boolean(family.card_number_masked) ||
			family.members.some(({ nik_masked }) => nik_masked),
	});
	const nikOf = (id: string) =>
		numbers?.members.find((member) => member.id === id)?.nik;

	const columns: DataColumn<MemberDetail>[] = [
		{
			header: "Nama",
			cell: (member) => (
				<span className="flex flex-wrap items-center gap-x-2 gap-y-1">
					<Link
						to="/admin/kependudukan/penduduk/$id"
						params={{ id: member.id }}
						// On a phone the whole row is the link.
						className="font-medium whitespace-normal underline-offset-4 wrap-anywhere hover:underline max-md:after:absolute max-md:after:inset-0"
					>
						{member.name}
					</Link>
					<StateBadge state={member.state} />
				</span>
			),
		},
		{
			header: "Hubungan",
			cell: (member) => wordsOf(lists.relationship, member.relationship),
		},
		{ header: "L/P", cell: (member) => sexLetter(member.sex) },
		{
			header: "Tanggal lahir",
			cell: (member) =>
				member.birth_date ? bornText(member.birth_date, today) : null,
		},
		{
			header: "NIK",
			labelled: true,
			cell: (member) =>
				member.nik_masked ? (
					<span className="inline-flex flex-wrap items-center gap-x-2 gap-y-1">
						<NumberText full={nikOf(member.id)} masked={member.nik_masked} />
						{member.nik_mismatch ? (
							<Badge variant="warning">Tidak cocok</Badge>
						) : null}
					</span>
				) : null,
		},
	];

	const menu = (member: MemberDetail) =>
		canChange || isActive(member) ? (
			<RowMenu label={`Menu ${member.name}`}>
				{canChange ? (
					<DropdownMenuItem onClick={() => setMoving(member)}>
						Pindahkan ke keluarga lain
					</DropdownMenuItem>
				) : (
					<RecordItems
						forms={["death", "departure", "regroup"]}
						of={{ keluarga: family.id, warga: member.id }}
					/>
				)}
			</RowMenu>
		) : null;

	return (
		<>
			<Card className="gap-3 p-4 md:p-5">
				<Facts className="lg:grid-cols-3">
					<Fact label="Nomor KK">
						{family.card_number_masked ? (
							<NumberText
								full={numbers?.card_number}
								masked={family.card_number_masked}
							/>
						) : null}
					</Fact>
					<Fact label="Alamat">{family.address}</Fact>
					<Fact label="RT">
						<RtLink place={family.place} />
					</Fact>
				</Facts>
				{button}
			</Card>
			{family.members.some(isActive) ? null : (
				<p className="text-sm/relaxed">
					{family.members.length > 0
						? "Tidak ada lagi yang tinggal di keluarga ini."
						: "Keluarga ini kosong karena catatan yang membuatnya dibatalkan."}
				</p>
			)}
			{family.members.length > 0 ? (
				<section aria-label="Anggota" className="grid gap-3">
					<h2 className="text-base font-semibold">
						Anggota ({family.members.length})
					</h2>
					<DataTable
						rows={family.members}
						rowKey={(member) => member.id}
						columns={columns}
						menu={canChange || canRecord ? menu : undefined}
					/>
				</section>
			) : null}
			{session.population_locked ? <FamilyHistory id={family.id} /> : null}
			<TransferDialog
				member={moving}
				family={family}
				onClose={() => setMoving(null)}
				onMoved={(now) => {
					// An empty Family is gone, so its page is too.
					if (family.members.length > 1) return;
					void navigate({
						to: "/admin/kependudukan/keluarga/$id",
						params: { id: now.family.id },
						replace: true,
					});
				}}
			/>
		</>
	);
}
