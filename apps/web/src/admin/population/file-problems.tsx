import { useId } from "react";
import { noteGroups, SETTLED_TOGETHER } from "@/admin/population/import-groups";
import { useHamletTerm } from "@/admin/population/place-picker";
import type { ImportCode, RefusedFamily } from "@/api/generated/model";
import { importLabels } from "@/lib/import-labels";

// By now the place is chosen and the word is a field of the form.
const SETTLED_BY_NOW: readonly ImportCode[] = [
	...SETTLED_TOGETHER,
	"two_places",
];

/** Over the form of a refused Family: what the file has wrong about it. */
export function FileProblems({ family }: Readonly<{ family: RefusedFamily }>) {
	const id = useId();
	const labels = importLabels(useHamletTerm());
	return (
		<section
			aria-labelledby={id}
			className="grid gap-2 rounded-lg bg-warning-tint px-4 pt-3 pb-1 text-sm/relaxed"
		>
			<h2 id={id} className="font-semibold">
				Yang perlu dibetulkan
				<span className="font-normal"> (baris {family.row} di berkas)</span>
			</h2>
			<ul className="lg:columns-2 lg:gap-10">
				{noteGroups(family.problems).map(({ code, lines }) => {
					const { title, refused, inForm, family: isWhole } = labels[code];
					const names = isWhole
						? []
						: lines.map(({ name, row }) => name ?? `baris ${row}`);
					return (
						<li
							key={code}
							className="max-w-prose break-inside-avoid pb-2 wrap-anywhere"
						>
							<strong className="font-medium">{title}</strong>
							{names.length > 0 ? `: ${names.join(", ")}` : null}.{" "}
							{SETTLED_BY_NOW.includes(code) ? null : (inForm ?? refused)}
						</li>
					);
				})}
			</ul>
		</section>
	);
}
