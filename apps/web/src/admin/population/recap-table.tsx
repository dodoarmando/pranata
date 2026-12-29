import { useId } from "react";
import { monthName } from "@/admin/population/months";
import type { Balance, Counts, Four, MonthDetail } from "@/api/generated/model";
import {
	Table,
	TableBody,
	TableCaption,
	TableCell,
	TableFooter,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { formatCount } from "@/lib/format-count";
import { hamletLabel } from "@/lib/region-labels";
import { cn } from "@/lib/utils";

// Column by column in the order of the book B.3 (D-86), so that the paper and
// the screen can be held side by side.

type Part = "opening" | "born" | "arrived" | "died" | "left" | "closing";

const PARTS: readonly { part: Part; label: string }[] = [
	{ part: "opening", label: "Awal bulan" },
	{ part: "born", label: "Lahir" },
	{ part: "arrived", label: "Datang" },
	{ part: "died", label: "Meninggal" },
	{ part: "left", label: "Pindah" },
	{ part: "closing", label: "Akhir bulan" },
];

interface PeopleColumn {
	key: keyof Four;
	label: string;
}

const NATIONALS_ONLY: readonly PeopleColumn[] = [
	{ key: "wni_l", label: "L" },
	{ key: "wni_p", label: "P" },
];
const EVERYONE: readonly PeopleColumn[] = [
	{ key: "wna_l", label: "WNA L" },
	{ key: "wna_p", label: "WNA P" },
	{ key: "wni_l", label: "WNI L" },
	{ key: "wni_p", label: "WNI P" },
];
const OF_A_BALANCE = ["KK", "Anggota", "Jiwa"];

const peopleOf = (count: Four | Balance): Four =>
	"people" in count ? count.people : count;

const hasForeigners = (counts: Counts) =>
	PARTS.some(({ part }) => {
		const { wna_l, wna_p } = peopleOf(counts[part]);
		return wna_l + wna_p > 0;
	});

export const peopleIn = ({ people }: Balance): number =>
	people.wni_l + people.wni_p + people.wna_l + people.wna_p;

function figuresOf(
	count: Four | Balance,
	columns: readonly PeopleColumn[],
): number[] {
	const people = peopleOf(count);
	const figures = columns.map(({ key }) => people[key]);
	if (!("people" in count)) return figures;
	const all = peopleIn(count);
	return [...figures, count.families, all - count.families, all];
}

// Where a group of columns begins.
const START = "border-l";
// The Hamlet stays in sight while the figures scroll under it.
const NAME = "sticky left-0 z-1 min-w-28 whitespace-normal border-r text-left";

/**
 * The Monthly Recap, a Hamlet a row, and the notes below it. Where it is wider
 * than its place, it scrolls in its frame.
 */
export function RecapTable({
	detail: { line, rows, total },
	term,
}: Readonly<{ detail: MonthDetail; term: string }>) {
	const caption = useId();
	const foreigners = [total, ...rows.map(({ counts }) => counts)].some(
		hasForeigners,
	);
	const people = foreigners ? EVERYONE : NATIONALS_ONLY;
	const columnsOf = (part: Part) => [
		...people.map(({ label }) => label),
		...(part === "opening" || part === "closing" ? OF_A_BALANCE : []),
	];
	return (
		<>
			<Table
				scroller={{ role: "region", "aria-labelledby": caption, tabIndex: 0 }}
				// Narrow cells: a Village of WNI alone then fits at 1280 px.
				className="tabular-nums [&_td]:px-2 [&_th]:px-2"
			>
				<TableCaption
					id={caption}
					className="mt-0 caption-top border-b text-left"
				>
					{/* The caption is as wide as the table; its words stay in sight. */}
					<span className="sticky left-0 inline-block max-w-[min(48rem,calc(100vw-2.5rem))] px-3 py-2.5">
						Jumlah penduduk {monthName(line.month)}. L = laki-laki, P =
						perempuan, KK = kepala keluarga.
						{foreigners ? null : " Semuanya WNI."} Kalau tidak semua kolom
						kelihatan, geser tabel ke samping.
					</span>
				</TableCaption>
				<TableHeader>
					<TableRow>
						<TableHead
							scope="col"
							rowSpan={2}
							className={cn(NAME, "bg-muted align-bottom")}
						>
							{term}
						</TableHead>
						{PARTS.map(({ part, label }) => (
							<TableHead
								key={part}
								scope="colgroup"
								colSpan={columnsOf(part).length}
								className={cn(START, "text-center")}
							>
								{label}
							</TableHead>
						))}
					</TableRow>
					<TableRow>
						{PARTS.map(({ part }) =>
							columnsOf(part).map((label, index) => (
								<TableHead
									key={`${part}-${label}`}
									scope="col"
									className={cn(index === 0 && START, "text-right")}
								>
									{label}
								</TableHead>
							)),
						)}
					</TableRow>
				</TableHeader>
				<TableBody>
					{rows.map(({ id, name, counts }) => (
						<TableRow key={id}>
							<TableHead scope="row" className={cn(NAME, "bg-background")}>
								{hamletLabel(term, name)}
							</TableHead>
							<Figures counts={counts} people={people} />
						</TableRow>
					))}
				</TableBody>
				<TableFooter>
					<TableRow>
						<TableHead scope="row" className={cn(NAME, "bg-muted")}>
							Seluruh desa
						</TableHead>
						<Figures counts={total} people={people} />
					</TableRow>
				</TableFooter>
			</Table>
			<HamletNotes rows={rows} term={term} />
		</>
	);
}

/** The column "Ket" of the book, not in the table: there it is out of sight. */
function HamletNotes({
	rows,
	term,
}: Readonly<{ rows: MonthDetail["rows"]; term: string }>) {
	const heading = useId();
	const noted = rows.filter(({ notes }) => notes.length > 0);
	if (noted.length === 0) return null;
	return (
		<section aria-labelledby={heading} className="grid gap-3 text-sm/relaxed">
			<h2 id={heading} className="font-medium">
				Keterangan
			</h2>
			<dl className="grid max-w-prose gap-3">
				{noted.map(({ id, name, notes }) => (
					<div key={id} className="grid gap-1">
						<dt className="text-muted-foreground">{hamletLabel(term, name)}</dt>
						<dd>
							<Notes notes={notes} />
						</dd>
					</div>
				))}
			</dl>
		</section>
	);
}

export function Notes({ notes }: Readonly<{ notes: readonly string[] }>) {
	return (
		<ul className="grid gap-1">
			{notes.map((note, index) => (
				// biome-ignore lint/suspicious/noArrayIndexKey: two can read alike
				<li key={index}>{note}</li>
			))}
		</ul>
	);
}

function Figures({
	counts,
	people,
}: Readonly<{ counts: Counts; people: readonly PeopleColumn[] }>) {
	return PARTS.map(({ part }) =>
		figuresOf(counts[part], people).map((figure, index) => (
			<TableCell
				// biome-ignore lint/suspicious/noArrayIndexKey: the columns stand still
				key={`${part}-${index}`}
				className={cn("text-right", index === 0 && START)}
			>
				{formatCount(figure)}
			</TableCell>
		)),
	);
}
