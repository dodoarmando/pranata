import { useRouteContext } from "@tanstack/react-router";
import { type DataColumn, DataTable } from "@/admin/data-table";
import { errorMessage } from "@/admin/government/error-message";
import { Empty, RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { monthName, monthStatus } from "@/admin/population/months";
import { UndoLock } from "@/admin/population/undo-lock";
import type { MonthLine } from "@/api/generated/model";
import { useListMonths } from "@/api/generated/population/population";
import { Badge } from "@/components/ui/badge";
import { can } from "@/lib/permissions";

const COLUMNS: DataColumn<MonthLine>[] = [
	{
		header: "Bulan",
		width: "w-[40%]",
		cell: ({ month }) => (
			<span className="font-medium">{monthName(month)}</span>
		),
	},
	{
		header: "Keadaan",
		cell: (line) => {
			const { label, waits } = monthStatus(line);
			return waits ? (
				<Badge variant="warning">{label}</Badge>
			) : (
				<Badge variant="secondary" className="bg-muted">
					{label}
				</Badge>
			);
		},
	},
];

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
