import { Link, useRouteContext } from "@tanstack/react-router";
import { type DataColumn, DataTable } from "@/admin/data-table";
import { errorMessage } from "@/admin/government/error-message";
import { Empty, RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { monthName, monthPath, monthStatus } from "@/admin/population/months";
import { peopleIn } from "@/admin/population/recap-table";
import { UndoLock } from "@/admin/population/undo-lock";
import type { MonthLine } from "@/api/generated/model";
import { useListMonths } from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { formatCount } from "@/lib/format-count";
import { can } from "@/lib/permissions";

/** Said of a month that has no figures (`closing` is null). */
export const NOT_COMPUTED = "Belum dapat dihitung. Hubungi pengelola server.";

const COLUMNS: DataColumn<MonthLine>[] = [
	{
		header: "Bulan",
		width: "w-[30%]",
		cell: ({ month, closing }) =>
			closing ? (
				<Link
					to="/admin/kependudukan/rekap/$month"
					params={{ month: monthPath(month) }}
					className="font-medium underline-offset-4 hover:underline max-md:after:absolute max-md:after:inset-0"
				>
					{monthName(month)}
				</Link>
			) : (
				<span className="font-medium">{monthName(month)}</span>
			),
	},
	{
		header: "Akhir bulan",
		width: "w-[35%]",
		cell: ({ closing }) =>
			closing
				? `${formatCount(peopleIn(closing))} orang, ${formatCount(closing.families)} KK`
				: NOT_COMPUTED,
	},
	{
		header: "Keadaan",
		cell: (line) => <MonthBadge line={line} />,
	},
];

/** How far a month is; in colour when somebody has to act on it. */
export function MonthBadge({ line }: Readonly<{ line: MonthLine }>) {
	const { label, waits } = monthStatus(line);
	return waits ? (
		<Badge variant="warning">{label}</Badge>
	) : (
		<Badge variant="secondary" className="bg-muted">
			{label}
		</Badge>
	);
}

/** One line per month since the lock, and the way back while there is one. */
export function MonthsPage() {
	const { session } = useRouteContext({ from: "/admin" });
	return (
		<>
			{can(session, "resident.write") ? <UndoLock /> : null}
			<Months />
		</>
	);
}

function Months() {
	const months = useListMonths();
	if (!months.data) {
		return months.isError ? (
			<PageError>{errorMessage(months.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	return (
		<>
			{months.isRefetchError ? (
				<RefreshFailed onRetry={() => void months.refetch()} />
			) : null}
			{months.data.length > 0 ? (
				<DataTable
					rows={months.data}
					rowKey={({ month }) => month}
					columns={COLUMNS}
				/>
			) : (
				<Empty>Rekap dimulai bulan depan, jadi belum ada isinya.</Empty>
			)}
		</>
	);
}
