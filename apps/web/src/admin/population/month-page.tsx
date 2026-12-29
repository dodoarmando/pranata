import { Link, useRouteContext } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { CloseDialog } from "@/admin/population/close-dialog";
import { MonthPrint } from "@/admin/population/month-print";
import {
	closableFrom,
	inTheWayOf,
	monthName,
	monthPath,
} from "@/admin/population/months";
import { MonthBadge, NOT_COMPUTED } from "@/admin/population/months-list";
import { useHamletTerm } from "@/admin/population/place-picker";
import { RecapTable } from "@/admin/population/recap-table";
import { ReopenDialog } from "@/admin/population/reopen-dialog";
import { SendDialog } from "@/admin/population/send-dialog";
import type {
	MonthAction,
	MonthDetail,
	MonthLine,
} from "@/api/generated/model";
import {
	printMutations,
	printRecap,
	useGetMonth,
	useListMonths,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { can } from "@/lib/permissions";
import { formatTypedDate } from "@/lib/typed-date";

/** One month of the recap: its figures, its books and what comes next (D-82). */
export function MonthPage({ month }: Readonly<{ month: string }>) {
	const detail = useGetMonth(monthPath(month));
	if (!detail.data) {
		return detail.isError ? (
			<NoMonth month={month} error={detail.error} />
		) : (
			<PageLoading />
		);
	}
	return (
		<>
			{detail.isRefetchError ? (
				<RefreshFailed onRetry={() => void detail.refetch()} />
			) : null}
			<Month detail={detail.data} />
		</>
	);
}

/** The API only says that it failed; the list knows which has no figures. */
function NoMonth({
	month,
	error,
}: Readonly<{ month: string; error: unknown }>) {
	const { data, isPending } = useListMonths();
	if (isPending) return <PageLoading />;
	const line = data?.find((line) => line.month === month);
	return (
		<PageError>
			{line && !line.closing ? NOT_COMPUTED : errorMessage(error)}
		</PageError>
	);
}

function Month({ detail }: Readonly<{ detail: MonthDetail }>) {
	const term = useHamletTerm();
	const { line } = detail;
	// What was not done, because the month is not as the User saw it.
	const [changed, setChanged] = useState<"close" | "send" | null>(null);
	return (
		<>
			{changed === "close" && line.state === "open" ? (
				<Warning>
					Ada yang baru saja dicatat, jadi {monthName(line.month)} belum
					ditutup. Angka di bawah ini sudah yang terbaru. Periksa lagi, lalu
					tutup bulan ini.
				</Warning>
			) : null}
			{changed === "send" && line.state !== "sent" ? (
				<Warning>
					{monthName(line.month)} berubah sejak Anda membukanya, jadi belum
					ditandai terkirim. Angka di bawah ini sudah yang terbaru. Cocokkan
					lagi dengan buku yang dikirim ke kecamatan.
				</Warning>
			) : null}
			<NotAddingUp detail={detail} />
			<NextStep
				detail={detail}
				onAsk={() => setChanged(null)}
				onChanged={setChanged}
			/>
			<div className="flex flex-wrap gap-2">
				<MonthPrint
					label="Cetak buku mutasi"
					line={line}
					print={printMutations}
				/>
				<MonthPrint
					label="Cetak buku rekapitulasi"
					line={line}
					print={printRecap}
				/>
			</div>
			<RecapTable detail={detail} term={term} />
		</>
	);
}

function Warning({ children }: Readonly<{ children: ReactNode }>) {
	return (
		<div
			role="alert"
			className="max-w-prose rounded-lg bg-warning-tint px-4 py-3 text-sm/relaxed text-warning"
		>
			{children}
		</div>
	);
}

/** The recap contradicts the residents: a defect that no official can mend. */
export function NotAddingUp({ detail }: Readonly<{ detail: MonthDetail }>) {
	const { difference, line } = detail;
	if (difference === null || difference === undefined) return null;
	return (
		<Warning>
			<p className="font-medium">
				Rekap ini tidak cocok dengan data penduduk: {difference} orang terhitung
				berbeda.
			</p>
			<p>
				Ini kesalahan aplikasi, bukan kesalahan Anda. Jangan memakai angka ini
				untuk laporan. Hubungi pengelola server dan sebutkan bulannya,{" "}
				{monthName(line.month)}. Bulan tidak dapat ditutup sampai ini
				diperbaiki.
			</p>
		</Warning>
	);
}

const LABELS: Record<MonthAction, string> = {
	close: "Tutup bulan",
	reopen: "Buka lagi",
	send: "Tandai terkirim",
};

/** How far the month is, what has to be done now, and the buttons for it. */
function NextStep({
	detail,
	onAsk,
	onChanged,
}: Readonly<{
	detail: MonthDetail;
	onAsk: () => void;
	onChanged: (what: "close" | "send") => void;
}>) {
	const { session } = useRouteContext({ from: "/admin" });
	const [asking, setAsking] = useState<MonthAction | null>(null);
	const { line, sent_note } = detail;
	const actions = can(session, "resident.write") ? line.can : [];
	const stop = () => setAsking(null);
	return (
		<Card className="flex-row flex-wrap items-center justify-between gap-x-6 gap-y-3 p-4">
			<div className="grid min-w-0 justify-items-start gap-2 text-sm/relaxed">
				<MonthBadge line={line} />
				<p className="max-w-prose">
					<WhatNow line={line} />
				</p>
				{sent_note ? (
					<p className="max-w-prose wrap-anywhere">Catatan: {sent_note}</p>
				) : null}
			</div>
			<div className="flex flex-wrap gap-2 empty:hidden">
				{actions.map((action) => (
					<Button
						key={action}
						type="button"
						variant={action === "reopen" ? "outline" : "default"}
						onClick={() => {
							onAsk();
							setAsking(action);
						}}
					>
						{LABELS[action]}
					</Button>
				))}
			</div>
			{/* Also once it is too late for one: it says why it was refused. */}
			<CloseDialog
				open={asking === "close"}
				detail={detail}
				onClose={stop}
				onChanged={() => onChanged("close")}
			/>
			<ReopenDialog
				open={asking === "reopen"}
				month={line.month}
				onClose={stop}
			/>
			<SendDialog
				open={asking === "send"}
				detail={detail}
				onClose={stop}
				onChanged={() => onChanged("send")}
			/>
		</Card>
	);
}

function WhatNow({ line }: Readonly<{ line: MonthLine }>): ReactNode {
	if (line.state === "sent") {
		return "Laporan bulan ini sudah dikirim dan tidak dapat diubah lagi.";
	}
	if (line.state === "closed") {
		return "Cetak kedua bukunya dan minta tanda tangan. Setelah laporannya dikirim ke kecamatan, tandai terkirim.";
	}
	if (!line.ended) {
		return `Angkanya masih dapat berubah. Bulan ini dapat ditutup mulai ${formatTypedDate(closableFrom(line.month))}.`;
	}
	if (line.can.includes("close")) {
		return "Periksa angkanya. Kalau sudah benar, tutup bulan ini supaya bukunya dapat ditandatangani.";
	}
	return <NotYet month={line.month} />;
}

/** Why a month that is over cannot be closed. */
function NotYet({ month }: Readonly<{ month: string }>): ReactNode {
	const { data } = useListMonths();
	const earlier = data ? inTheWayOf(month, data) : null;
	if (earlier) {
		return (
			<>
				Bulan ini baru dapat ditutup setelah{" "}
				<Link
					to="/admin/kependudukan/rekap/$month"
					params={{ month: monthPath(earlier) }}
					className="font-medium underline underline-offset-4"
				>
					{monthName(earlier)}
				</Link>{" "}
				ditandai terkirim.
			</>
		);
	}
	return data
		? "Bulan ini belum dapat ditutup, karena rekap tidak cocok dengan data penduduk. Ini kesalahan aplikasi. Hubungi pengelola server."
		: "Bulan ini belum dapat ditutup.";
}
