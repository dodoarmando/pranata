import { Link } from "@tanstack/react-router";
import { useId } from "react";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { type DataColumn, DataTable } from "@/admin/data-table";
import { byHamlet, useHamletTerm } from "@/admin/population/place-picker";
import type { Missing, RtProgress } from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { formatAuditTime } from "@/lib/audit-time";
import { hamletLabel, rtLabel } from "@/lib/region-labels";

// In the order staff look for them: what the lock will ask for comes first.
const MISSING: [keyof Missing, string][] = [
	["birth_date", "tanggal lahir"],
	["citizenship", "kewarganegaraan"],
	["nik", "NIK"],
	["card_number", "nomor KK"],
	["marital_status", "status perkawinan"],
];

/** "2 tanggal lahir, 1 NIK", or null when nothing is missing. */
export function missingText(missing: Missing): string | null {
	const parts = MISSING.filter(([field]) => missing[field] > 0).map(
		([field, label]) => `${missing[field]} ${label}`,
	);
	return parts.length > 0 ? parts.join(", ") : null;
}

/**
 * How the RTs stand with their check on paper. One without Families is not
 * counted: there is nothing to check (D-78).
 */
export function checkCounts(rts: readonly RtProgress[]): {
	filled: number;
	checked: number;
	// Ticked, but no longer what the RT head saw.
	changed: number;
} {
	const filled = rts.filter((rt) => rt.families > 0);
	const ticked = filled.filter((rt) => rt.checked_at);
	const changed = ticked.filter((rt) => rt.changed_since_check).length;
	return {
		filled: filled.length,
		checked: ticked.length - changed,
		changed,
	};
}

/** "Sudah, hari ini 08.30" */
function checkedText(checkedAt: string, timeZone: string): string {
	const time = formatAuditTime(checkedAt, timeZone).replace(",", "");
	return `Sudah, ${time.charAt(0).toLowerCase()}${time.slice(1)}`;
}

function CheckState({
	rt,
	timeZone,
}: Readonly<{ rt: RtProgress; timeZone: string }>) {
	if (!rt.checked_at) return <Badge variant="outline">Belum</Badge>;
	return rt.changed_since_check ? (
		<Badge variant="warning">Berubah sejak diperiksa</Badge>
	) : (
		<Badge variant="secondary" className="bg-muted">
			{checkedText(rt.checked_at, timeZone)}
		</Badge>
	);
}

/** How far every RT is, with a table per Hamlet. */
export function ProgressTable({ rts }: Readonly<{ rts: RtProgress[] }>) {
	const term = useHamletTerm();
	const timeZone = useTimeZone();
	const id = useId();
	const columns: DataColumn<RtProgress>[] = [
		{
			header: "RT",
			width: "w-[20%]",
			cell: ({ place }) => (
				<Link
					to="/admin/kependudukan/data-awal/rt/$rtId"
					params={{ rtId: place.rt_id }}
					className="font-medium underline-offset-4 hover:underline"
				>
					{rtLabel(place, term)}
				</Link>
			),
		},
		{
			header: "KK",
			labelled: true,
			width: "w-[10%]",
			cell: (rt) => rt.families,
		},
		{
			header: "Jiwa",
			labelled: true,
			width: "w-[10%]",
			cell: (rt) => rt.residents,
		},
		{
			header: "Belum lengkap",
			labelled: true,
			width: "w-[38%]",
			cell: (rt) => {
				const text = missingText(rt.missing);
				return text ? <span className="whitespace-normal">{text}</span> : null;
			},
		},
		{
			header: "Diperiksa",
			labelled: true,
			// Without a Family there is nothing to check.
			cell: (rt) =>
				rt.families > 0 ? <CheckState rt={rt} timeZone={timeZone} /> : null,
		},
	];
	return byHamlet(rts).map((hamlet) => (
		<section
			key={hamlet.id}
			aria-labelledby={`${id}-${hamlet.id}`}
			className="grid gap-3"
		>
			<h2 id={`${id}-${hamlet.id}`} className="text-base font-semibold">
				{hamletLabel(term, hamlet.name)}
			</h2>
			<DataTable
				rows={hamlet.rows}
				rowKey={(rt) => rt.place.rt_id}
				columns={columns}
			/>
		</section>
	));
}
