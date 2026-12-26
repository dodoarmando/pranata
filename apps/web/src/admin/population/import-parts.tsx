import { type ReactNode, useId } from "react";
import { Button } from "@/components/ui/button";
import { formatCount } from "@/lib/format-count";

/** A titled part of an import's result. */
export function Part({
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

/** The button that shows the next `step` entries of a long list. */
export function More({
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
