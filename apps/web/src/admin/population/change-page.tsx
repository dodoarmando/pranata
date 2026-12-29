import { Link } from "@tanstack/react-router";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { type DataColumn, DataTable } from "@/admin/data-table";
import { errorMessage } from "@/admin/government/error-message";
import { RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { CHANGE_LABELS } from "@/admin/population/change-words";
import { ChangeMarks } from "@/admin/population/event-list";
import {
	Fact,
	Facts,
	PlaceName,
	StateBadge,
	wordsOf,
} from "@/admin/population/facts";
import { WithLists } from "@/admin/population/lists";
import type {
	ChangeDetail,
	ChangedFamily,
	ChangedPerson,
	PopulationLists,
} from "@/api/generated/model";
import { useGetChange } from "@/api/generated/population/population";
import { Card } from "@/components/ui/card";
import { formatTypedDate } from "@/lib/typed-date";
import { toZonedInput } from "@/lib/village-time";

/** "Kematian", as the heading of the page. */
export function ChangeTitle({ id }: Readonly<{ id: string }>) {
	const { data } = useGetChange(id);
	if (!data) return "Catatan peristiwa";
	return (
		<span className="flex flex-wrap items-center gap-x-3 gap-y-1">
			{CHANGE_LABELS[data.kind]}
			<ChangeMarks change={data} />
		</span>
	);
}

/** One recorded change, with everyone and every Family it concerns. */
export function ChangePage({ id }: Readonly<{ id: string }>) {
	const change = useGetChange(id);
	if (!change.data) {
		return change.isError ? (
			<PageError>{errorMessage(change.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	return (
		<>
			{change.isRefetchError ? (
				<RefreshFailed onRetry={() => void change.refetch()} />
			) : null}
			<WithLists>
				{(lists) => <Change change={change.data} lists={lists} />}
			</WithLists>
		</>
	);
}

// What the free place of an event is.
const PLACE_LABELS: Partial<Record<ChangeDetail["kind"], string>> = {
	death: "Tempat meninggal",
	arrival: "Datang dari",
	departure: "Pindah ke",
};

function Change({
	change,
	lists,
}: Readonly<{ change: ChangeDetail; lists: PopulationLists }>) {
	const zone = useTimeZone();
	const dayOf = (at: string) => formatTypedDate(toZonedInput(at, zone).date);
	const placeLabel = PLACE_LABELS[change.kind];
	return (
		<>
			<Card className="gap-3 p-4 md:p-5">
				<Facts className="lg:grid-cols-3">
					<Fact label="Tanggal">{formatTypedDate(change.happened_on)}</Fact>
					{placeLabel ? <Fact label={placeLabel}>{change.place}</Fact> : null}
					<Fact label="Dicatat pada">{dayOf(change.recorded_at)}</Fact>
					{change.voided ? (
						<>
							<Fact label="Dibatalkan pada">{dayOf(change.voided.at)}</Fact>
							<Fact label="Alasan pembatalan">{change.voided.reason}</Fact>
						</>
					) : null}
				</Facts>
			</Card>
			<People change={change} lists={lists} />
			<Families change={change} />
		</>
	);
}

function People({
	change: { people, voided },
	lists,
}: Readonly<{ change: ChangeDetail; lists: PopulationLists }>) {
	const relationship = (person: ChangedPerson) => {
		const now = wordsOf(lists.relationship, person.after.relationship);
		const was = wordsOf(lists.relationship, person.before?.relationship);
		return was && was !== now ? `${was}, menjadi ${now}` : now;
	};
	const columns: DataColumn<ChangedPerson>[] = [
		{
			header: "Nama",
			cell: ({ id, name, after, entry_voided }) => (
				<span className="flex flex-wrap items-center gap-x-2 gap-y-1">
					{entry_voided ? (
						// They were never here, so they have no page.
						<span className="font-medium whitespace-normal wrap-anywhere">
							{name}
						</span>
					) : (
						<Link
							to="/admin/kependudukan/penduduk/$id"
							params={{ id }}
							className="font-medium whitespace-normal underline-offset-4 wrap-anywhere hover:underline max-md:after:absolute max-md:after:inset-0"
						>
							{name}
						</Link>
					)}
					{/* Once it is voided, they are what they were before it. */}
					{voided ? null : <StateBadge state={after.state} />}
				</span>
			),
		},
		{ header: "Hubungan", cell: relationship },
	];
	return (
		<section aria-label="Orang" className="grid gap-3">
			<h2 className="text-base font-semibold">Orang ({people.length})</h2>
			<DataTable rows={people} rowKey={({ id }) => id} columns={columns} />
		</section>
	);
}

function Families({
	change: { families, people },
}: Readonly<{ change: ChangeDetail }>) {
	// Of one that came into being with a voided change nothing is left.
	const gone = ({ created, family }: ChangedFamily) =>
		created &&
		people.some(
			({ after, entry_voided }) => entry_voided && after.family === family.id,
		);
	const columns: DataColumn<ChangedFamily>[] = [
		{
			header: "Keluarga",
			cell: (one) => {
				const name = one.family.head_name ?? "Tanpa kepala keluarga";
				return gone(one) ? (
					name
				) : (
					<Link
						to="/admin/kependudukan/keluarga/$id"
						params={{ id: one.family.id }}
						className="font-medium whitespace-normal underline-offset-4 wrap-anywhere hover:underline max-md:after:absolute max-md:after:inset-0"
					>
						{name}
					</Link>
				);
			},
		},
		{
			header: "RT",
			cell: ({ place_before, place_after, family }) => {
				const now = place_after ?? family.place;
				const moved = place_before && place_before.rt_id !== now.rt_id;
				return (
					<span className="whitespace-normal">
						{moved ? (
							<>
								<PlaceName place={place_before} />, menjadi{" "}
							</>
						) : null}
						<PlaceName place={now} />
					</span>
				);
			},
		},
	];
	return (
		<section aria-label="Keluarga" className="grid gap-3">
			<h2 className="text-base font-semibold">Keluarga ({families.length})</h2>
			<DataTable
				rows={families}
				rowKey={({ family }) => family.id}
				columns={columns}
			/>
		</section>
	);
}
