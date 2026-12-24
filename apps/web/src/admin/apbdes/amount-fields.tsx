import type { ReactNode } from "react";
import type { AmountsForm } from "@/admin/amounts-form";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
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
				onBlur={() => form.blur(line)}
			/>
			<p
				id={`${id}-error`}
				role={error ? "alert" : undefined}
				className="text-xs/relaxed text-destructive empty:hidden"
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
			<Card>
				<CardHeader>
					<CardTitle>Pendapatan</CardTitle>
				</CardHeader>
				<CardContent className="grid gap-4 sm:grid-cols-2">
					{group(INCOME_KEYS)}
				</CardContent>
			</Card>
			<Card>
				<CardHeader>
					<CardTitle>Belanja per bidang</CardTitle>
				</CardHeader>
				<CardContent className="grid gap-4 sm:grid-cols-2">
					{group(SPENDING_KEYS)}
				</CardContent>
			</Card>
			<Card>
				<CardHeader>
					<CardTitle>Pembiayaan</CardTitle>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					<div className="grid gap-4 sm:grid-cols-2">
						{group(FINANCING_KEYS)}
					</div>
					<dl>
						<Figure label="Pembiayaan netto" value={sums.net_financing} />
					</dl>
				</CardContent>
			</Card>
			<Card>
				<CardHeader>
					<CardTitle>Ringkasan</CardTitle>
				</CardHeader>
				<CardContent>
					<dl className="grid gap-3 sm:grid-cols-2">
						<Figure label="Jumlah pendapatan" value={sums.income} />
						<Figure label="Jumlah belanja" value={sums.spending} />
						<Figure label="Surplus/defisit" value={sums.surplus} />
						<Figure label="Sisa lebih (SiLPA)" value={sums.remaining} />
					</dl>
				</CardContent>
			</Card>
		</>
	);
}

function Figure({ label, value }: Readonly<{ label: string; value: number }>) {
	return (
		<div className="flex items-baseline justify-between gap-3 sm:flex-col sm:items-start">
			<dt className="text-xs/relaxed text-muted-foreground">{label}</dt>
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
			<span className="w-16 shrink-0 text-right text-xs/relaxed tabular-nums text-muted-foreground">
				{formatPercent(bp)}
			</span>
		</div>
	);
}
