import { Link, useRouteContext } from "@tanstack/react-router";
import { ArrowLeftRightIcon, PencilIcon } from "lucide-react";
import { type ReactNode, useState } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { Empty, RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { CHANGE_LABELS, PLACE_IS } from "@/admin/population/change-words";
import { isActive } from "@/admin/population/event-draft";
import { ChangeMarks } from "@/admin/population/event-list";
import {
	bornText,
	Fact,
	Facts,
	headOf,
	PlaceName,
	recordedWords,
	relationText,
	StateBadge,
	useToday,
	wordsOf,
} from "@/admin/population/facts";
import { useLists, WithLists } from "@/admin/population/lists";
import { PrintButton } from "@/admin/population/print-dialog";
import { RecordMenu } from "@/admin/population/record-menu";
import { NumberText, useReveal } from "@/admin/population/reveal";
import { TransferDialog } from "@/admin/population/transfer-dialog";
import { useCanChange, useCanRecord } from "@/admin/population/use-can-change";
import { useSudo } from "@/admin/sudo";
import type {
	MemberDetail,
	PersonEvent,
	PopulationLists,
	ResidentDetail,
} from "@/api/generated/model";
import {
	printResidentRecord,
	revealResident,
	useGetResident,
} from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { Button, ButtonLink } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { can } from "@/lib/permissions";
import { formatTypedDate } from "@/lib/typed-date";

const TIMEOUT_MS = 30_000;

/** Their name, as the heading of the page alone (D-70). */
export function ResidentName({ id }: Readonly<{ id: string }>): ReactNode {
	const { data } = useGetResident(id);
	if (!data) return "Data warga";
	return (
		<span className="flex flex-wrap items-center gap-x-3 gap-y-1">
			{data.resident.name}
			<StateBadge state={data.resident.state} />
		</span>
	);
}

/** Who they are in which Family, and where: what is looked up most. */
export function ResidentSummary({ id }: Readonly<{ id: string }>) {
	const { data } = useGetResident(id);
	const lists = useLists();
	if (!data) return null;
	return (
		<>
			{lists
				? `${relationText(data.resident.relationship, headOf(data.family), lists)} · `
				: null}
			<PlaceName place={data.family.place} />
		</>
	);
}

/**
 * Everything recorded about them and what was done with it, for when they ask
 * (D-94). It changes nothing, so it stays on a locked Baseline.
 */
export function ResidentPrint({ id }: Readonly<{ id: string }>) {
	const { session } = useRouteContext({ from: "/admin" });
	const { data } = useGetResident(id);
	const sudo = useSudo();
	if (!data || !can(session, "resident.sensitive")) return null;
	return (
		<PrintButton
			label="Cetak data dan riwayat"
			note="Untuk warga yang meminta datanya sendiri. Periksa dulu identitas peminta."
			print={(paper) => sudo(() => printResidentRecord(id, { paper }))}
		/>
	);
}

/** What the User may do about them, before the lock and after it. */
export function ResidentActions({ id }: Readonly<{ id: string }>) {
	const { data } = useGetResident(id);
	const canChange = useCanChange();
	const canRecord = useCanRecord();
	const [moving, setMoving] = useState(false);
	if (!data || !(canChange || canRecord)) return null;
	const { resident, family } = data;
	return (
		<>
			{canChange ? (
				<Button type="button" variant="outline" onClick={() => setMoving(true)}>
					<ArrowLeftRightIcon data-icon="inline-start" />
					Pindahkan ke keluarga lain
				</Button>
			) : null}
			<ButtonLink
				variant={canRecord ? "outline" : "default"}
				render={
					<Link
						to="/admin/kependudukan/keluarga/$id/ubah"
						params={{ id: family.id }}
					/>
				}
			>
				<PencilIcon data-icon="inline-start" />
				Ubah
			</ButtonLink>
			<RecordMenu
				forms={isActive(resident) ? ["death", "departure", "regroup"] : []}
				of={{ keluarga: family.id, warga: id }}
			/>
			<TransferDialog
				member={moving ? resident : null}
				family={family}
				onClose={() => setMoving(false)}
			/>
		</>
	);
}

/** Everything recorded about one person (D-63), and their Family. */
export function ResidentPage({ id }: Readonly<{ id: string }>) {
	const person = useGetResident(id);
	if (!person.data) {
		return person.isError ? (
			<PageError>{errorMessage(person.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	return (
		<>
			{person.isRefetchError ? (
				<RefreshFailed onRetry={() => void person.refetch()} />
			) : null}
			<div className="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_20rem]">
				<WithLists>
					{(lists) => (
						<>
							<div className="grid gap-5">
								<Person detail={person.data} lists={lists} />
								<Events events={person.data.events} />
							</div>
							<FamilyCard detail={person.data} lists={lists} />
						</>
					)}
				</WithLists>
			</div>
		</>
	);
}

interface PartProps {
	detail: ResidentDetail;
	lists: PopulationLists;
}

function Person({ detail, lists }: Readonly<PartProps>) {
	const { resident, family } = detail;
	const today = useToday();
	const { numbers, button } = useReveal({
		version: `${family.id} ${family.updated_at}`,
		ask: () =>
			revealResident(resident.id, { signal: AbortSignal.timeout(TIMEOUT_MS) }),
		hasNumbers: Boolean(resident.nik_masked ?? family.card_number_masked),
	});
	return (
		<Card className="gap-5 p-4 md:p-5">
			<div className="grid gap-3">
				<Facts>
					<Fact label="NIK">
						{resident.nik_masked ? (
							<Nik resident={resident} full={numbers?.nik} />
						) : null}
					</Fact>
					<Fact label="Nomor KK">
						{family.card_number_masked ? (
							<NumberText
								full={numbers?.card_number}
								masked={family.card_number_masked}
							/>
						) : null}
					</Fact>
				</Facts>
				{button}
			</div>
			<div className="border-t pt-5">
				<Facts>
					<Fact label="Tanggal lahir">
						{resident.birth_date ? bornText(resident.birth_date, today) : null}
					</Fact>
					<Fact label="Tempat lahir">{resident.birth_place}</Fact>
					<Fact label="Jenis kelamin">{wordsOf(lists.sex, resident.sex)}</Fact>
					<Fact label="Agama">
						{recordedWords(resident, "religion", lists)}
					</Fact>
					<Fact label="Pendidikan">
						{recordedWords(resident, "education", lists)}
					</Fact>
					<Fact label="Pekerjaan">
						{recordedWords(resident, "occupation", lists)}
					</Fact>
					<Fact label="Status perkawinan">
						{recordedWords(resident, "marital_status", lists)}
					</Fact>
					<Fact label="Kewarganegaraan">
						{recordedWords(resident, "citizenship", lists)}
					</Fact>
					<Fact label="Nama ayah">{resident.father_name}</Fact>
					<Fact label="Nama ibu">{resident.mother_name}</Fact>
					<Fact label="Dapat membaca">
						{recordedWords(resident, "reads", lists)}
					</Fact>
					<Fact label="Keterangan">{resident.notes}</Fact>
				</Facts>
			</div>
		</Card>
	);
}

/** The NIK, and whether it says another birth date or sex (D-72). */
function Nik({
	resident,
	full,
}: Readonly<{ resident: MemberDetail; full?: string | null }>) {
	return (
		<span className="flex flex-wrap items-center gap-x-2 gap-y-1">
			<NumberText full={full} masked={resident.nik_masked} />
			{resident.nik_mismatch ? (
				<Badge variant="warning">
					Tidak cocok dengan tanggal lahir atau jenis kelamin
				</Badge>
			) : null}
		</span>
	);
}

/** What happened to them since the lock, in the words of their print (D-94). */
function Events({ events }: Readonly<{ events: PersonEvent[] }>) {
	const { session } = useRouteContext({ from: "/admin" });
	if (!session.population_locked) return null;
	return (
		<section aria-label="Peristiwa dan perpindahan" className="grid gap-3">
			<h2 className="text-base font-semibold">Peristiwa dan perpindahan</h2>
			{events.length > 0 ? (
				<ul className="divide-y rounded-xl border bg-card text-sm/relaxed">
					{events.map((event, index) => (
						<li
							// biome-ignore lint/suspicious/noArrayIndexKey: an event of a person has no id, and none is added or removed here.
							key={index}
							className="grid gap-x-4 gap-y-1 px-4 py-2.5 sm:grid-cols-[6.5rem_minmax(0,1fr)_minmax(0,1.5fr)]"
						>
							<span className="tabular-nums">
								{formatTypedDate(event.happened_on)}
							</span>
							<span className="flex flex-wrap items-center gap-x-2 gap-y-1">
								{CHANGE_LABELS[event.kind]}
								<ChangeMarks change={event} />
							</span>
							<span className="text-muted-foreground wrap-anywhere">
								{event.place ? `${PLACE_IS[event.kind]}${event.place}` : null}
							</span>
						</li>
					))}
				</ul>
			) : (
				<Empty>Belum ada peristiwa atau perpindahan yang dicatat.</Empty>
			)}
		</section>
	);
}

function FamilyCard({ detail, lists }: Readonly<PartProps>) {
	const { resident, family } = detail;
	return (
		<Card className="gap-3 p-4 text-sm/relaxed">
			<div className="flex items-center justify-between gap-3">
				<h2 className="text-base font-semibold">Keluarga</h2>
				<Link
					to="/admin/kependudukan/keluarga/$id"
					params={{ id: family.id }}
					className="underline underline-offset-4"
				>
					Lihat keluarga
				</Link>
			</div>
			<p className="wrap-anywhere">
				{family.address ? `${family.address}, ` : null}
				<PlaceName place={family.place} />
			</p>
			<ul className="divide-y border-t">
				{family.members.map((member) => (
					<li key={member.id} className="grid gap-0.5 py-2 last:pb-0">
						{member.id === resident.id ? (
							<span className="font-medium wrap-anywhere">{member.name}</span>
						) : (
							<Link
								to="/admin/kependudukan/penduduk/$id"
								params={{ id: member.id }}
								className="justify-self-start font-medium wrap-anywhere underline-offset-4 hover:underline"
							>
								{member.name}
							</Link>
						)}
						<span className="flex flex-wrap items-center gap-2 text-muted-foreground">
							{wordsOf(lists.relationship, member.relationship)}
							<StateBadge state={member.state} />
						</span>
					</li>
				))}
			</ul>
		</Card>
	);
}
