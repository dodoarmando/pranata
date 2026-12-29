import { Link } from "@tanstack/react-router";
import { CircleCheckIcon, LockIcon } from "lucide-react";
import { type ReactNode, useId, useState } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { RefreshFailed } from "@/admin/government/shared";
import { PlaceName } from "@/admin/population/facts";
import { LockDialog } from "@/admin/population/lock-dialog";
import {
	groupProblems,
	type ProblemGroup,
} from "@/admin/population/lock-problems";
import { useHamletTerm } from "@/admin/population/place-picker";
import type { LockProblem } from "@/api/generated/model";
import { useGetLockCheck } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { formatCount } from "@/lib/format-count";
import { hamletLabel, rtLabel } from "@/lib/region-labels";

// More of one kind would push the table of the RTs out of sight.
const SHOWN = 3;

/** What still stands in the way of the lock (D-78), and the lock itself. */
export function LockPanel() {
	const id = useId();
	const check = useGetLockCheck();
	const [asking, setAsking] = useState(false);
	const { data } = check;
	const blocking = groupProblems(data?.blocking ?? []);
	const warnings = groupProblems(data?.warnings ?? []);
	return (
		<section aria-labelledby={id}>
			<Card className="gap-4 p-4 md:p-5">
				<div className="grid gap-1">
					<h2 id={id} className="text-base font-semibold">
						Kunci data awal
					</h2>
					<p className="max-w-prose text-muted-foreground">
						Kunci data setelah semua RT diperiksa. Setelah dikunci, kelahiran,
						kematian, dan perpindahan dicatat satu per satu, dan rekap bulanan
						dimulai.
					</p>
				</div>
				{check.isRefetchError ? (
					<RefreshFailed onRetry={() => void check.refetch()} />
				) : null}
				{data ? (
					<>
						{blocking.length > 0 ? (
							<Problems
								intro="Belum dapat dikunci. Selesaikan dulu ini:"
								groups={blocking}
							/>
						) : (
							<div className="flex flex-wrap items-center gap-x-4 gap-y-3">
								<p className="flex items-center gap-2">
									<CircleCheckIcon
										aria-hidden="true"
										className="size-4 shrink-0 text-primary"
									/>
									Semua syarat sudah terpenuhi.
								</p>
								<Button type="button" onClick={() => setAsking(true)}>
									<LockIcon data-icon="inline-start" />
									Kunci data awal
								</Button>
							</div>
						)}
						{warnings.length > 0 ? (
							<Problems
								intro="Ini juga perlu dilihat, tetapi data tetap dapat dikunci:"
								groups={warnings}
							/>
						) : null}
						{/* Also while something new blocks: it says why it was refused. */}
						<LockDialog
							open={asking}
							check={data}
							onClose={() => setAsking(false)}
						/>
					</>
				) : check.isError ? (
					<p role="alert" className="text-destructive">
						{errorMessage(check.error)}
					</p>
				) : (
					<Skeleton className="h-16 w-full" />
				)}
			</Card>
		</section>
	);
}

function Problems({
	intro,
	groups,
}: Readonly<{ intro: string; groups: readonly ProblemGroup[] }>) {
	return (
		<div className="grid gap-3">
			<p>{intro}</p>
			<div className="grid items-start gap-x-8 gap-y-4 md:grid-cols-2 xl:grid-cols-3">
				{groups.map((group) => (
					<Group key={group.kind} group={group} />
				))}
			</div>
		</div>
	);
}

function Group({ group }: Readonly<{ group: ProblemGroup }>) {
	const id = useId();
	const [open, setOpen] = useState(false);
	const { title, problems } = group;
	const shown = open ? problems : problems.slice(0, SHOWN);
	return (
		<div className="grid min-w-0 justify-items-start gap-1">
			<h3 id={id} className="font-medium">
				{title}
			</h3>
			{problems.length > 0 ? (
				<ul aria-labelledby={id} className="grid gap-1">
					{shown.map((problem) => (
						<li
							key={problem.family?.id ?? problem.place?.rt_id}
							className="flex flex-wrap gap-x-2 wrap-anywhere"
						>
							<ProblemLine problem={problem} />
						</li>
					))}
				</ul>
			) : null}
			{problems.length > SHOWN ? (
				<Button
					type="button"
					variant="outline"
					size="sm"
					className="mt-1"
					aria-expanded={open}
					onClick={() => setOpen(!open)}
				>
					{open ? "Tampilkan sebagian" : "Tampilkan semua"}
					<span className="sr-only">({title})</span>
				</Button>
			) : null}
		</div>
	);
}

const LINK = "font-medium underline underline-offset-4";

// "Keluarga Sutrisno, RT 003 RW 001, Dusun Mawar", or the RT alone.
function ProblemLine({ problem }: Readonly<{ problem: LockProblem }>) {
	const term = useHamletTerm();
	const { family, place, kind, count } = problem;
	if (!place) return null;
	if (family) {
		return (
			<>
				<Link
					to="/admin/kependudukan/keluarga/$id"
					params={{ id: family.id }}
					className={LINK}
				>
					{family.head_name
						? `Keluarga ${family.head_name}`
						: "Keluarga tanpa kepala"}
				</Link>
				<Detail>
					{count > 1 ? `${formatCount(count)} orang, ` : null}
					<PlaceName place={place} />
				</Detail>
			</>
		);
	}
	const detail = [
		// Without RWs the RT names its Hamlet already.
		place.rw ? hamletLabel(term, place.hamlet) : null,
		kind === "rt_not_checked" ? `${formatCount(count)} KK` : null,
	].filter(Boolean);
	return (
		<>
			<Link
				to="/admin/kependudukan/data-awal/rt/$rtId"
				params={{ rtId: place.rt_id }}
				className={LINK}
			>
				{rtLabel(place, term)}
			</Link>
			{detail.length > 0 ? <Detail>{detail.join(", ")}</Detail> : null}
		</>
	);
}

function Detail({ children }: Readonly<{ children: ReactNode }>) {
	return <span className="text-muted-foreground">{children}</span>;
}
