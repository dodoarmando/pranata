import { Link } from "@tanstack/react-router";
import { CircleCheckIcon } from "lucide-react";
import { type Ref, useEffect, useMemo, useRef, useState } from "react";
import { noteGroups } from "@/admin/population/import-groups";
import { More, Part } from "@/admin/population/import-parts";
import { Aside, Refused } from "@/admin/population/import-refused";
import {
	asideOf,
	hasNewChoices,
	type ImportState,
	leftToType,
} from "@/admin/population/import-store";
import { isNeeded } from "@/admin/population/import-words";
import { useHamletTerm } from "@/admin/population/place-picker";
import type { ImportLine, ImportReport } from "@/api/generated/model";
import {
	Accordion,
	AccordionContent,
	AccordionItem,
	AccordionTrigger,
} from "@/components/ui/accordion";
import { Button, ButtonLink } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { formatCount } from "@/lib/format-count";
import {
	ABOUT_THE_FILE,
	type ImportLabel,
	type ImportLabels,
	importLabels,
	LAYOUT_LABELS,
} from "@/lib/import-labels";

// A file can hold hundreds, so a list starts short and grows by this.
const NOTES_SHOWN = 60;

/** What the file holds, what happens to it, and what is left to do. */
export function ImportResult({
	now,
	report,
	onCheck,
	onTake,
}: Readonly<{
	now: ImportState;
	report: ImportReport;
	onCheck: () => void;
	onTake: () => void;
}>) {
	const term = useHamletTerm();
	const labels = useMemo(() => importLabels(term), [term]);
	const left = leftToType(now);
	const aside = asideOf(now);
	const typed = report.refused.length - left.length - aside.length;
	// What the file has to say about itself stands apart from what becomes of
	// its Families.
	const ofFamilies = report.notes.filter(
		({ code }) => !ABOUT_THE_FILE.has(code),
	);
	const skipped = report.notes.filter(({ code }) => code === "not_living_here");
	const assumesCitizenship = report.notes.some(
		({ code }) => code === "citizenship_assumed",
	);
	const isAllRecorded = left.length === 0 && aside.length === 0;
	const { taken, pending } = now;
	// The button that was pressed is gone by now.
	const outcome = useRef<HTMLDivElement>(null);
	const told = useRef(taken);
	useEffect(() => {
		if (taken !== told.current) outcome.current?.focus();
		told.current = taken;
	}, [taken]);
	return (
		<div className="grid gap-6" aria-busy={pending !== null}>
			{taken ? (
				<Taken
					ref={outcome}
					families={taken.families}
					left={left.length}
					isAllRecorded={isAllRecorded}
				/>
			) : null}
			<div className="grid gap-3">
				<dl className="grid gap-3 sm:grid-cols-3">
					<Count label="Siap diambil" count={report.ready} />
					<Count label="Perlu diketik" count={left.length} />
					<Count
						label="Sudah tercatat"
						count={report.already_recorded + typed}
					/>
				</dl>
				<p className="text-sm text-muted-foreground">
					Di berkas {LAYOUT_LABELS[report.layout]} ini ada{" "}
					{formatCount(report.families)} keluarga, {formatCount(report.people)}{" "}
					orang.
					{aside.length > 0
						? ` ${formatCount(aside.length)} keluarga dilewati.`
						: null}
				</p>
				{assumesCitizenship ? (
					<p className="rounded-lg bg-warning-tint px-4 py-3 text-sm/relaxed text-warning">
						{labels.citizenship_assumed.noted}
					</p>
				) : null}
			</div>
			<TakeButton
				now={now}
				ready={report.ready}
				left={left.length}
				isAllRecorded={isAllRecorded}
				onTake={onTake}
			/>
			{ofFamilies.length > 0 ? (
				<Notes
					title="Siap diambil, tetapi perlu dilihat lagi"
					notes={ofFamilies}
					labels={labels}
				/>
			) : null}
			{taken && taken.notes.length > 0 ? (
				<Notes
					title="Sudah diambil, tetapi perlu dilihat lagi"
					description="Catatan ini hanya ada sampai halaman ini ditutup atau dimuat ulang."
					notes={taken.notes}
					labels={labels}
				/>
			) : null}
			{left.length > 0 ? (
				<Refused now={now} left={left} labels={labels} onCheck={onCheck} />
			) : null}
			{aside.length > 0 ? <Aside families={aside} shown={now.shown} /> : null}
			{skipped.length > 0 ? (
				<Notes
					title="Tidak diambil dari berkas"
					notes={skipped}
					labels={labels}
				/>
			) : null}
		</div>
	);
}

function Count({ label, count }: Readonly<{ label: string; count: number }>) {
	return (
		<div className="flex items-baseline justify-between gap-3 rounded-lg border bg-card px-4 py-3 sm:grid sm:justify-stretch sm:gap-1">
			<dt className="text-sm text-muted-foreground">{label}</dt>
			<dd className="text-2xl font-semibold tabular-nums">
				{formatCount(count)}{" "}
				<span className="text-sm font-normal text-muted-foreground">
					keluarga
				</span>
			</dd>
		</div>
	);
}

const ALL_RECORDED = "Semua keluarga di berkas ini sudah tercatat.";

function Taken({
	ref,
	families,
	left,
	isAllRecorded,
}: Readonly<{
	ref: Ref<HTMLDivElement>;
	families: number;
	left: number;
	isAllRecorded: boolean;
}>) {
	return (
		<div
			ref={ref}
			tabIndex={-1}
			className="scroll-mt-16 outline-none flex flex-wrap items-center gap-x-4 gap-y-2 rounded-lg bg-primary-tint px-4 py-3 text-sm/relaxed"
		>
			<CircleCheckIcon
				aria-hidden="true"
				className="size-5 shrink-0 text-primary"
			/>
			<p className="min-w-0 flex-1 basis-60">
				{families > 0 ? (
					<>
						<strong>{formatCount(families)} keluarga sudah diambil</strong> dan
						tercatat di RT masing-masing.
					</>
				) : (
					<>
						Tidak ada keluarga baru yang diambil.
						{left > 0 ? " Yang belum tercatat perlu diketik." : null}
						{isAllRecorded ? ` ${ALL_RECORDED}` : null}
					</>
				)}
			</p>
			<ButtonLink
				variant="outline"
				size="sm"
				render={<Link to="/admin/kependudukan/data-awal" />}
			>
				Lihat data awal
			</ButtonLink>
		</div>
	);
}

// Takes over what is ready, after one question.
function TakeButton({
	now,
	ready,
	left,
	isAllRecorded,
	onTake,
}: Readonly<{
	now: ImportState;
	ready: number;
	left: number;
	isAllRecorded: boolean;
	onTake: () => void;
}>) {
	const [asking, setAsking] = useState(false);
	const { pending, words } = now;
	const unmatched = words.filter(
		({ list, value }) => !value && !isNeeded(list),
	).length;
	const changed = hasNewChoices(now);
	if (ready === 0 && pending !== "take") {
		return now.taken ? null : (
			<p className="text-sm/relaxed">
				{isAllRecorded
					? ALL_RECORDED
					: "Belum ada keluarga yang siap diambil dari berkas ini."}
			</p>
		);
	}
	return (
		<div className="flex flex-wrap items-center gap-x-4 gap-y-2">
			<Button
				type="button"
				size="lg"
				disabled={pending !== null || changed}
				onClick={() => setAsking(true)}
			>
				{pending === "take"
					? "Mengambil…"
					: `Ambil ${formatCount(ready)} keluarga`}
			</Button>
			{changed ? (
				<p className="text-sm text-warning">
					Tekan Periksa lagi dulu, supaya pilihan Anda ikut dihitung.
				</p>
			) : null}
			<Dialog open={asking} onOpenChange={setAsking}>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>
							Ambil {formatCount(ready)} keluarga dari berkas?
						</DialogTitle>
						<DialogDescription>
							Mereka langsung tercatat di RT masing-masing dan bisa diperbaiki
							satu per satu.
							{left > 0
								? ` ${formatCount(left)} keluarga lain tetap di daftar untuk diketik.`
								: null}
						</DialogDescription>
					</DialogHeader>
					{unmatched > 0 ? (
						<p className="text-warning">
							{formatCount(unmatched)} kata belum dicocokkan. Isian itu akan
							kosong dan harus dilengkapi satu per satu.
						</p>
					) : null}
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							onClick={() => setAsking(false)}
						>
							Batal
						</Button>
						<Button
							type="button"
							onClick={() => {
								setAsking(false);
								onTake();
							}}
						>
							Ambil
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</div>
	);
}

// One line per reason. The names behind it are drawn only when it is opened.
function Notes({
	title,
	description,
	notes,
	labels,
}: Readonly<{
	title: string;
	description?: string;
	notes: readonly ImportLine[];
	labels: ImportLabels;
}>) {
	const groups = useMemo(() => noteGroups(notes), [notes]);
	return (
		<Part title={title} description={description}>
			<Accordion multiple className="divide-y rounded-lg border bg-card">
				{groups.map(({ code, lines }) => (
					<AccordionItem key={code} value={code}>
						<AccordionTrigger
							className="px-4 py-3"
							header={(props) => <h4 {...props} />}
						>
							<span className="min-w-0 flex-1">{labels[code].title}</span>
							<span className="font-normal text-muted-foreground tabular-nums">
								{formatCount(lines.length)}
							</span>
						</AccordionTrigger>
						<AccordionContent className="px-4 pb-4">
							<NoteLines lines={lines} label={labels[code]} />
						</AccordionContent>
					</AccordionItem>
				))}
			</Accordion>
		</Part>
	);
}

function NoteLines({
	lines,
	label,
}: Readonly<{ lines: readonly ImportLine[]; label: ImportLabel }>) {
	const [shown, setShown] = useState(NOTES_SHOWN);
	return (
		<div className="grid gap-3 text-sm/relaxed">
			<p className="max-w-prose text-muted-foreground">{label.noted}</p>
			<ul className="gap-x-8 sm:columns-2 lg:columns-3">
				{lines.slice(0, shown).map((line) => (
					<li
						key={line.row}
						className="flex break-inside-avoid justify-between gap-3 border-b py-1"
					>
						<span className="min-w-0 wrap-anywhere">
							{label.family ? "Keluarga " : null}
							{line.name ?? "Tanpa nama"}
						</span>
						<span className="shrink-0 text-muted-foreground tabular-nums">
							baris {line.row}
						</span>
					</li>
				))}
			</ul>
			<More
				hidden={lines.length - shown}
				step={NOTES_SHOWN}
				what="orang"
				onMore={() => setShown(shown + NOTES_SHOWN)}
			/>
		</div>
	);
}
