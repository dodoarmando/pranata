import { TriangleAlertIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { AmountsForm } from "@/admin/amounts-form";
import { FormSection } from "@/admin/page";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import {
	FINANCING_KEYS,
	formatPercent,
	INCOME_KEYS,
	LINE_LABELS,
	type LineKey,
	SPENDING_KEYS,
	toAmounts,
	totals,
} from "@/lib/apbdes";
import { formatRupiah } from "@/lib/rupiah";

const fieldId = (prefix: string, key: LineKey) =>
	`${prefix}-${key.replace(".", "-")}`;

export function AmountField({
	form,
	prefix,
	line,
	aside,
}: Readonly<{
	form: AmountsForm;
	prefix: string;
	line: LineKey;
	aside?: ReactNode;
}>) {
	const id = fieldId(prefix, line);
	const error = form.errors[line];
	return (
		<div className="flex flex-col gap-1.5">
			<Label htmlFor={id}>{LINE_LABELS[line]}</Label>
			<Input
				id={id}
				name={line}
				inputMode="numeric"
				autoComplete="off"
				className="text-right tabular-nums"
				aria-invalid={error ? true : undefined}
				aria-describedby={`${id}-error`}
				value={form.text[line]}
				onChange={(event) => form.change(line, event.target.value)}
				placeholder="0"
				onFocus={() => form.focus(line)}
				onBlur={() => form.blur(line)}
			/>
			<p
				id={`${id}-error`}
				role={error ? "alert" : undefined}
				className="text-sm/relaxed text-destructive empty:hidden"
			>
				{error}
			</p>
			{aside}
		</div>
	);
}

// The four cards of a set of amounts. `aside` adds something under an input.
export function AmountsCards({
	form,
	prefix,
	aside,
}: Readonly<{
	form: AmountsForm;
	prefix: string;
	aside: (line: LineKey, spendingTotal: number) => ReactNode;
}>) {
	const sums = totals(toAmounts(form.values));
	const group = (keys: LineKey[]) =>
		keys.map((line) => (
			<AmountField
				key={line}
				form={form}
				prefix={prefix}
				line={line}
				aside={aside(line, sums.spending)}
			/>
		));
	return (
		<>
			<FormSection title="Pendapatan">
				<div className="grid gap-4 sm:grid-cols-2">{group(INCOME_KEYS)}</div>
			</FormSection>
			<FormSection title="Belanja per bidang">
				<div className="grid gap-4 sm:grid-cols-2">{group(SPENDING_KEYS)}</div>
			</FormSection>
			<FormSection title="Pembiayaan">
				<div className="grid gap-4 sm:grid-cols-2">{group(FINANCING_KEYS)}</div>
				<dl>
					<Figure label="Pembiayaan netto" value={sums.net_financing} />
				</dl>
			</FormSection>
			<FormSection title="Ringkasan">
				<dl className="grid gap-3 sm:grid-cols-2">
					<Figure label="Jumlah pendapatan" value={sums.income} />
					<Figure label="Jumlah belanja" value={sums.spending} />
					<Figure label="Surplus/defisit" value={sums.surplus} />
					<Figure label="Sisa lebih (SiLPA)" value={sums.remaining} />
				</dl>
				{sums.remaining < 0 ? (
					<Alert>
						<TriangleAlertIcon aria-hidden="true" />
						<AlertTitle>Anggaran belum seimbang</AlertTitle>
						<AlertDescription>
							Belanja melebihi pendapatan dan pembiayaan sebesar{" "}
							{formatRupiah(-sums.remaining)}. Periksa lagi angkanya sebelum
							disimpan.
						</AlertDescription>
					</Alert>
				) : null}
			</FormSection>
		</>
	);
}

function Figure({ label, value }: Readonly<{ label: string; value: number }>) {
	return (
		<div className="flex items-baseline justify-between gap-3 sm:flex-col sm:items-start">
			<dt className="text-sm/relaxed text-muted-foreground">{label}</dt>
			<dd className="font-medium tabular-nums">{formatRupiah(value)}</dd>
		</div>
	);
}

export function ShareBar({
	label,
	bp,
}: Readonly<{ label: string; bp: number | null }>) {
	return (
		<div className="flex items-center gap-3">
			<Progress
				value={bp === null ? 0 : bp / 100}
				aria-label={`Porsi ${label} dari total belanja`}
			/>
			<span className="w-16 shrink-0 text-right text-sm/relaxed tabular-nums text-muted-foreground">
				{formatPercent(bp)}
			</span>
		</div>
	);
}
