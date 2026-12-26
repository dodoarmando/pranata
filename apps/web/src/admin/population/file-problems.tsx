import { useId } from "react";
import {
	eachOnce,
	noteGroups,
	SETTLED_TOGETHER,
} from "@/admin/population/import-groups";
import { useHamletTerm } from "@/admin/population/place-picker";
import type {
	ImportCode,
	ImportLine,
	RefusedFamily,
} from "@/api/generated/model";
import type { ImportLabels } from "@/lib/import-labels";
import { importLabels } from "@/lib/import-labels";

/** What is wrong, a line each: "SUMINAH: NIK bukan 16 angka". */
export function ProblemList({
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
