import { Link, useNavigate, useRouteContext } from "@tanstack/react-router";
import { CircleCheckIcon } from "lucide-react";
import {
	type ReactNode,
	type Ref,
	useEffect,
	useId,
	useMemo,
	useRef,
	useState,
} from "react";
import {
	eachOnce,
	isAboutPlace,
	noteGroups,
	type RefusedGroup,
	refusedGroups,
	SETTLED_TOGETHER,
} from "@/admin/population/import-groups";
import {
	hasNewChoices,
	type ImportState,
	leftToType,
	markOpened,
	showMore,
} from "@/admin/population/import-store";
import { isNeeded } from "@/admin/population/import-words";
import { PlacePicker, useHamletTerm } from "@/admin/population/place-picker";
import { useVillage } from "@/admin/village-mark";
import type {
	ImportCode,
	ImportLine,
	ImportReport,
	RefusedFamily,
} from "@/api/generated/model";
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
import { Field, FieldLabel } from "@/components/ui/field";
import { formatCount } from "@/lib/format-count";
import {
	type ImportLabel,
	importLabels,
	LAYOUT_LABELS,
} from "@/lib/import-labels";
import { can } from "@/lib/permissions";

// A file can hold hundreds of each, so a list starts short and grows by this.
const FAMILIES_SHOWN = 20;
const NOTES_SHOWN = 60;
// Of one Family; its form shows them all.
const PROBLEMS_SHOWN = 4;

type Labels = Readonly<Record<ImportCode, ImportLabel>>;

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
	const typed = report.refused.length - left.length;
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
			{taken ? <Taken ref={outcome} families={taken.families} /> : null}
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
				</p>
			</div>
			<TakeButton
				now={now}
				ready={report.ready}
				left={left.length}
				onTake={onTake}
			/>
			{report.notes.length > 0 ? (
				<Notes
					title="Siap diambil, tetapi perlu dilihat lagi"
					notes={report.notes}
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

function Taken({
	ref,
	families,
}: Readonly<{ ref: Ref<HTMLDivElement>; families: number }>) {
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
					"Tidak ada keluarga baru yang diambil. Semuanya sudah tercatat."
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
	onTake,
}: Readonly<{
	now: ImportState;
	ready: number;
	left: number;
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
				Belum ada keluarga yang siap diambil dari berkas ini.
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

function Part({
	title,
	description,
	children,
}: Readonly<{ title: string; description?: string; children: ReactNode }>) {
	const id = useId();
	return (
		<section aria-labelledby={id} className="grid gap-3">
			<div className="grid gap-0.5">
				<h3 id={id} className="text-base font-semibold">
					{title}
				</h3>
				{description ? (
					<p className="max-w-prose text-sm/relaxed text-muted-foreground">
						{description}
					</p>
				) : null}
			</div>
			{children}
		</section>
	);
}

function More({
	hidden,
	step,
	what,
	onMore,
}: Readonly<{
	hidden: number;
	step: number;
	what: string;
	onMore: () => void;
}>) {
	if (hidden <= 0) return null;
	return (
		<div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm">
			<Button type="button" variant="outline" size="sm" onClick={onMore}>
				Tampilkan {formatCount(Math.min(step, hidden))} lagi
			</Button>
			<span className="text-muted-foreground">
				{formatCount(hidden)} {what} belum ditampilkan
			</span>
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
	labels: Labels;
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

type PlaceGroup = RefusedGroup["places"][number];

const familiesOf = (places: readonly PlaceGroup[]) =>
	places.flatMap(({ families }) => families);

function Families({ count }: Readonly<{ count: number }>) {
	return (
		<span className="font-normal text-muted-foreground">
			{formatCount(count)} keluarga
		</span>
	);
}

const buttonId = (row: number) => `ketik-${row}`;

// The Families that are left, under what stops each of them.
function Refused({
	now,
	left,
	labels,
	onCheck,
}: Readonly<{
	now: ImportState;
	left: readonly RefusedFamily[];
	labels: Labels;
	onCheck: () => void;
}>) {
	const hasRw = useVillage()?.settings.region_has_rw ?? true;
	const groups = useMemo(() => refusedGroups(left, hasRw), [left, hasRw]);
	const [placing, setPlacing] = useState<RefusedFamily | null>(null);
	const goOn = useGoOn(now, groups);
	// A short list stands open. A long one starts with its reasons alone.
	const [open] = useState(() =>
		groups
			.filter(
				({ places }) =>
					left.length <= FAMILIES_SHOWN ||
					familiesOf(places).some(({ row }) => row === goOn),
			)
			.map(({ code }) => code),
	);
	const list = (code: ImportCode) => (place: PlaceGroup) => (
		<FamilyList
			key={place.name}
			name={`${code} ${place.name}`}
			families={place.families}
			code={code}
			labels={labels}
			shown={now.shown}
			goOn={goOn}
			onPlace={setPlacing}
		/>
	);
	return (
		<Part
			title={`Perlu diketik: ${formatCount(left.length)} keluarga`}
			description="Tekan Ketik untuk membuka formulir yang sudah berisi data dari berkas. Betulkan yang salah, lalu simpan."
		>
			<Accordion
				multiple
				defaultValue={open}
				className="divide-y rounded-lg border bg-card"
			>
				{groups.map(({ code, places }) => (
					<AccordionItem key={code} value={code}>
						<AccordionTrigger
							className="px-4 py-3"
							header={(props) => <h4 {...props} />}
						>
							<span className="min-w-0 flex-1">{labels[code].title}</span>
							<Families count={familiesOf(places).length} />
						</AccordionTrigger>
						<AccordionContent className="grid gap-3 px-4 pb-4">
							<p className="max-w-prose text-sm/relaxed text-muted-foreground">
								{labels[code].refused}
							</p>
							{isAboutPlace(code) ? (
								<>
									<PlaceActions now={now} onCheck={onCheck} />
									<Places places={places} goOn={goOn} list={list(code)} />
								</>
							) : (
								places.map(list(code))
							)}
						</AccordionContent>
					</AccordionItem>
				))}
			</Accordion>
			<PlaceDialog family={placing} onClose={() => setPlacing(null)} />
		</Part>
	);
}

/**
 * Where the User goes on after typing a Family: its place in the list, or the
 * next one once it is saved. The button there takes the focus, which also
 * scrolls to it.
 */
function useGoOn(
	{ opened, report, saved }: ImportState,
	groups: readonly RefusedGroup[],
): number | null {
	const hasRw = useVillage()?.settings.region_has_rw ?? true;
	const [row] = useState(() => {
		if (opened === null || !report) return null;
		const everyone = refusedGroups(report.refused, hasRw).flatMap((group) =>
			familiesOf(group.places).map((one) => one.row),
		);
		const at = everyone.indexOf(opened);
		const isLeft = (one: number) => !saved.has(one);
		return (
			everyone.slice(at).find(isLeft) ??
			everyone.slice(0, at).reverse().find(isLeft) ??
			null
		);
	});
	const ready = groups.length > 0;
	useEffect(() => {
		if (row !== null && ready) document.getElementById(buttonId(row))?.focus();
		markOpened(null);
	}, [row, ready]);
	return row;
}

// What settles a wrong place for all its Families at once.
function PlaceActions({
	now,
	onCheck,
}: Readonly<{ now: ImportState; onCheck: () => void }>) {
	const { session } = useRouteContext({ from: "/admin" });
	return (
		<div className="flex flex-wrap items-center gap-2">
			{can(session, "village.manage") ? (
				<ButtonLink
					variant="outline"
					size="sm"
					render={<Link to="/admin/desa/wilayah" />}
				>
					Buka Wilayah
				</ButtonLink>
			) : (
				<p className="text-sm text-muted-foreground">
					Minta pengelola data desa mengubah Wilayah.
				</p>
			)}
			<Button
				type="button"
				variant="outline"
				size="sm"
				disabled={now.pending !== null}
				onClick={onCheck}
			>
				{now.pending === "check" ? "Memeriksa…" : "Periksa lagi"}
			</Button>
		</div>
	);
}

// The RTs that Wilayah does not have, each with its Families behind it.
function Places({
	places,
	goOn,
	list,
}: Readonly<{
	places: readonly PlaceGroup[];
	goOn: number | null;
	list: (place: PlaceGroup) => ReactNode;
}>) {
	const [open] = useState(() =>
		places
			.filter(({ families }) => families.some(({ row }) => row === goOn))
			.map(({ name }) => name),
	);
	return (
		<Accordion
			multiple
			defaultValue={open}
			className="divide-y rounded-lg border"
		>
			{places.map((place) => (
				<AccordionItem key={place.name} value={place.name}>
					<AccordionTrigger
						className="px-4 py-3"
						header={(props) => <h5 {...props} />}
					>
						<span className="min-w-0 flex-1 wrap-anywhere">
							{place.name || "Tanpa RT"}
						</span>
						<Families count={place.families.length} />
					</AccordionTrigger>
					<AccordionContent className="px-4 pb-4">
						{list(place)}
					</AccordionContent>
				</AccordionItem>
			))}
		</Accordion>
	);
}

function FamilyList({
	name,
	families,
	code,
	labels,
	shown,
	goOn,
	onPlace,
}: Readonly<{
	// The list's own, for how much of it is shown.
	name: string;
	families: readonly RefusedFamily[];
	code: ImportCode;
	labels: Labels;
	shown: ImportState["shown"];
	goOn: number | null;
	onPlace: (family: RefusedFamily) => void;
}>) {
	const count = Math.max(
		shown[name] ?? FAMILIES_SHOWN,
		families.findIndex(({ row }) => row === goOn) + 1,
	);
	return (
		<div className="grid gap-3">
			<ul className="divide-y border-t">
				{families.slice(0, count).map((family) => (
					<Family
						key={family.row}
						family={family}
						code={code}
						labels={labels}
						onPlace={onPlace}
					/>
				))}
			</ul>
			<More
				hidden={families.length - count}
				step={FAMILIES_SHOWN}
				what="keluarga"
				onMore={() => showMore(name, count + FAMILIES_SHOWN)}
			/>
		</div>
	);
}

function Family({
	family,
	code,
	labels,
	onPlace,
}: Readonly<{
	family: RefusedFamily;
	code: ImportCode;
	labels: Labels;
	onPlace: (family: RefusedFamily) => void;
}>) {
	const { row, head_name: head, place, draft } = family;
	const name = head ?? "Tanpa nama kepala keluarga";
	// The heading above says what is wrong, and here with whom.
	const problems = eachOnce(family.problems);
	const lines = problems.filter(
		(line) =>
			line.code !== code &&
			// When the whole Family is there twice, so is everyone in it.
			!(code === "family_twice" && line.code === "person_twice"),
	);
	const about = labels[code].family
		? []
		: problems.flatMap((line) =>
				line.code === code && line.name ? [line.name] : [],
			);
	const typing = { id: buttonId(row), "aria-label": `Ketik ${name}` };
	return (
		<li className="flex items-start gap-4 py-3 text-sm/relaxed last:pb-0">
			<div className="min-w-0 flex-1">
				<p className="font-medium wrap-anywhere">{name}</p>
				<p className="text-muted-foreground">
					{[
						place || "Tanpa RT",
						`${draft.members.length} orang`,
						`baris ${row}`,
					].join(" · ")}
				</p>
				{about.length > 0 ? (
					<p className="wrap-anywhere">Orangnya: {about.join(", ")}</p>
				) : null}
				<ProblemList
					problems={lines.slice(0, PROBLEMS_SHOWN)}
					labels={labels}
				/>
				{lines.length > PROBLEMS_SHOWN ? (
					<p className="text-muted-foreground">
						dan {lines.length - PROBLEMS_SHOWN} catatan lain
					</p>
				) : null}
			</div>
			{draft.rt_id ? (
				<ButtonLink
					{...typing}
					variant="outline"
					size="sm"
					className="scroll-my-24"
					render={
						<Link
							to="/admin/kependudukan/data-awal/rt/$rtId/baru"
							params={{ rtId: draft.rt_id }}
							search={{ baris: row }}
						/>
					}
				>
					Ketik
				</ButtonLink>
			) : (
				<Button
					{...typing}
					type="button"
					variant="outline"
					size="sm"
					className="scroll-my-24"
					onClick={() => onPlace(family)}
				>
					Ketik
				</Button>
			)}
		</li>
	);
}

// What is wrong, a line each: "SUMINAH: NIK bukan 16 angka".
function ProblemList({
	problems,
	labels,
}: Readonly<{ problems: readonly ImportLine[]; labels: Labels }>) {
	return (
		<ul className="empty:hidden">
			{problems.map((line) => (
				<li key={`${line.row} ${line.code}`} className="wrap-anywhere">
					{labels[line.code].family
						? null
						: `${line.name ?? `Baris ${line.row}`}: `}
					{labels[line.code].title}
				</li>
			))}
		</ul>
	);
}

// By now the place is chosen and the word is a field of the form.
const SETTLED_BY_NOW: readonly ImportCode[] = [
	...SETTLED_TOGETHER,
	"two_places",
];

/** Over the form of a refused Family: what the file has wrong about it. */
export function FileProblems({ family }: Readonly<{ family: RefusedFamily }>) {
	const id = useId();
	const labels = importLabels(useHamletTerm());
	const advice = noteGroups(family.problems).flatMap(({ code }) =>
		SETTLED_BY_NOW.includes(code) ? [] : (labels[code].refused ?? []),
	);
	return (
		<section
			aria-labelledby={id}
			className="grid gap-2 rounded-lg bg-warning-tint px-4 py-3 text-sm/relaxed"
		>
			<h2 id={id} className="font-semibold">
				Yang perlu dibetulkan
				<span className="font-normal"> (baris {family.row} di berkas)</span>
			</h2>
			<ProblemList problems={eachOnce(family.problems)} labels={labels} />
			{advice.map((text) => (
				<p key={text} className="max-w-prose">
					{text}
				</p>
			))}
		</section>
	);
}

// The file leads to no RT, or to two, so the User says which one it is.
function PlaceDialog({
	family,
	onClose,
}: Readonly<{ family: RefusedFamily | null; onClose: () => void }>) {
	const navigate = useNavigate();
	const [rtId, setRtId] = useState("");
	function close() {
		setRtId("");
		onClose();
	}
	return (
		<Dialog open={family !== null} onOpenChange={(open) => !open && close()}>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Keluarga ini tinggal di RT mana?</DialogTitle>
					<DialogDescription>
						Di berkas tertulis: {family?.place || "tidak ada RT"}.
					</DialogDescription>
				</DialogHeader>
				<Field>
					<FieldLabel htmlFor="rt-keluarga">RT</FieldLabel>
					<PlacePicker
						id="rt-keluarga"
						value={rtId}
						placeholder="Pilih RT"
						onChange={setRtId}
					/>
				</Field>
				<DialogFooter>
					<Button type="button" variant="outline" onClick={close}>
						Batal
					</Button>
					<Button
						type="button"
						disabled={!rtId}
						onClick={() =>
							family &&
							void navigate({
								to: "/admin/kependudukan/data-awal/rt/$rtId/baru",
								params: { rtId },
								search: { baris: family.row },
							})
						}
					>
						Ketik
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
