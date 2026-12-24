import type { ReactNode } from "react";
import { AdminPage } from "@/admin/page";
import { formatClock } from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";
import { cn } from "@/lib/utils";

// The frame of an editor: its heading, when it last saved, and the notice of
// one that the User may only read.
export function EditorPage({
	heading,
	saved,
	savedAt,
	readOnly,
	timeZone,
	children,
}: Readonly<{
	heading: string;
	// "Draf tersimpan" or "Tersimpan".
	saved: string;
	savedAt: string | null;
	readOnly: boolean;
	timeZone: string;
	children: ReactNode;
}>) {
	return (
		<AdminPage
			title={heading}
			description={
				savedAt ? `${saved} · ${formatClock(savedAt, timeZone)}` : undefined
			}
		>
			{readOnly ? (
				<p role="note" className="border bg-muted/40 p-3 text-sm/relaxed">
					{messageFor("content_not_editable")}
				</p>
			) : null}
			{children}
		</AdminPage>
	);
}

// The fields of an editor: what is written on the left, at a width that stays
// readable, and what goes with it (category, cover) on the right.
export function EditorColumns({
	aside,
	children,
}: Readonly<{ aside?: ReactNode; children: ReactNode }>) {
	return (
		<div
			className={cn(
				"grid items-start gap-4",
				aside ? "lg:grid-cols-[minmax(0,1fr)_20rem]" : "max-w-3xl",
			)}
		>
			<div className="flex min-w-0 flex-col gap-4">{children}</div>
			{aside ? (
				<div className="flex min-w-0 flex-col gap-4">{aside}</div>
			) : null}
		</div>
	);
}
