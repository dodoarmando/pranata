import { Link, useNavigate, useRouteContext } from "@tanstack/react-router";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { flushSync } from "react-dom";
import {
	eachOnce,
	isAboutPlace,
	type RefusedGroup,
	refusedGroups,
} from "@/admin/population/import-groups";
import { More, Part } from "@/admin/population/import-parts";
import {
	type ImportState,
	markOpened,
	putAside,
	showMore,
	takeBack,
} from "@/admin/population/import-store";
import { PlacePicker } from "@/admin/population/place-picker";
import { useVillage } from "@/admin/village-mark";
import type {
	ImportCode,
	ImportLine,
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
import type { ImportLabels } from "@/lib/import-labels";
import { can } from "@/lib/permissions";

// A file can hold hundreds, so a list starts short and grows by this.
const FAMILIES_SHOWN = 20;
// Of one Family; its form shows them all.
const PROBLEMS_SHOWN = 4;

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
const ASIDE_ID = "dilewati";

/** The Families that are left to type, under what stops each of them. */
export function Refused({
	now,
	left,
	labels,
	onCheck,
}: Readonly<{
	now: ImportState;
	left: readonly RefusedFamily[];
	labels: ImportLabels;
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
			description="Tekan Ketik untuk membuka formulir yang sudah berisi data dari berkas. Betulkan yang salah, lalu simpan. Tekan Lewati kalau tidak perlu dicatat."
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
	{ opened, report }: ImportState,
	groups: readonly RefusedGroup[],
): number | null {
	const hasRw = useVillage()?.settings.region_has_rw ?? true;
	const [row] = useState(() => {
		if (opened === null || !report) return null;
		const everyone = refusedGroups(report.refused, hasRw).flatMap((group) =>
			familiesOf(group.places).map((one) => one.row),
		);
		const at = everyone.indexOf(opened);
		const left = new Set(
			groups.flatMap(({ places }) => familiesOf(places).map(({ row }) => row)),
		);
		const isLeft = (one: number) => left.has(one);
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
	labels: ImportLabels;
	shown: ImportState["shown"];
	goOn: number | null;
	onPlace: (family: RefusedFamily) => void;
}>) {
	const count = Math.max(
		shown[name] ?? FAMILIES_SHOWN,
		families.findIndex(({ row }) => row === goOn) + 1,
	);
	function skip({ row }: RefusedFamily) {
		const at = families.findIndex((one) => one.row === row);
		const next = families[at + 1] ?? families[at - 1];
		flushSync(() => putAside(row));
		// The button that was pressed is gone.
		document.getElementById(next ? buttonId(next.row) : ASIDE_ID)?.focus();
	}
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
						onSkip={skip}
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
	onSkip,
}: Readonly<{
	family: RefusedFamily;
	code: ImportCode;
	labels: ImportLabels;
	onPlace: (family: RefusedFamily) => void;
	onSkip: (family: RefusedFamily) => void;
}>) {
	const { row, draft } = family;
	const name = headOf(family);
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
				<WhoAndWhere family={family} />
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
			<div className="flex shrink-0 gap-1 max-sm:flex-col-reverse">
				<Button
					type="button"
					variant="ghost"
					size="sm"
					aria-label={`Lewati ${name}`}
					onClick={() => onSkip(family)}
				>
					Lewati
				</Button>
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
			</div>
		</li>
	);
}

function headOf({ head_name: head }: RefusedFamily): string {
	return head ?? "Tanpa nama kepala keluarga";
}

function WhoAndWhere({ family }: Readonly<{ family: RefusedFamily }>) {
	const { place, draft, row } = family;
	return (
		<>
			<p className="font-medium wrap-anywhere">{headOf(family)}</p>
			<p className="text-muted-foreground">
				{[
					place || "Tanpa RT",
					`${draft.members.length} orang`,
					`baris ${row}`,
				].join(" · ")}
			</p>
		</>
	);
}

/** The Families that the User will not type, with a way back. */
export function Aside({
	families,
	shown,
}: Readonly<{
	families: readonly RefusedFamily[];
	shown: ImportState["shown"];
}>) {
	const count = shown[ASIDE_ID] ?? FAMILIES_SHOWN;
	function restore(row: number) {
		flushSync(() => takeBack(row));
		// Its place in the list may be folded away.
		const back =
			document.getElementById(buttonId(row)) ??
			document.getElementById(ASIDE_ID);
		back?.focus();
	}
	return (
		<Accordion className="rounded-lg border bg-card">
			<AccordionItem value={ASIDE_ID}>
				<AccordionTrigger
					id={ASIDE_ID}
					className="scroll-my-24 px-4 py-3"
					header={(props) => <h3 {...props} />}
				>
					<span className="min-w-0 flex-1">Dilewati</span>
					<Families count={families.length} />
				</AccordionTrigger>
				<AccordionContent className="grid gap-3 px-4 pb-4">
					<p className="max-w-prose text-sm/relaxed text-muted-foreground">
						Keluarga ini tidak dicatat dari berkas. Tekan Kembalikan kalau
						ternyata perlu diketik.
					</p>
					<ul className="divide-y border-t">
						{families.slice(0, count).map((family) => (
							<li
								key={family.row}
								className="flex items-start gap-4 py-3 text-sm/relaxed last:pb-0"
							>
								<div className="min-w-0 flex-1">
									<WhoAndWhere family={family} />
								</div>
								<Button
									type="button"
									variant="outline"
									size="sm"
									aria-label={`Kembalikan ${headOf(family)}`}
									onClick={() => restore(family.row)}
								>
									Kembalikan
								</Button>
							</li>
						))}
					</ul>
					<More
						hidden={families.length - count}
						step={FAMILIES_SHOWN}
						what="keluarga"
						onMore={() => showMore(ASIDE_ID, count + FAMILIES_SHOWN)}
					/>
				</AccordionContent>
			</AccordionItem>
		</Accordion>
	);
}

// What is wrong, a line each: "SUMINAH: NIK bukan 16 angka".
function ProblemList({
	problems,
	labels,
}: Readonly<{ problems: readonly ImportLine[]; labels: ImportLabels }>) {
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
