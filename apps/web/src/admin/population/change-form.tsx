import { Link } from "@tanstack/react-router";
import type { KeyboardEvent, ReactNode } from "react";
import { FormBar, SaveButton } from "@/admin/page";
import type { ChangeFormState } from "@/admin/population/use-change-form";
import { enterGoesOn } from "@/admin/population/use-form-errors";
import { useGetPopulationStatus } from "@/api/generated/population/population";
import { messageFor } from "@/lib/errors";

/** Leads to a recorded change beside the form, which stays as it is. */
export function ChangeLink({
	id,
	children,
}: Readonly<{ id: string; children: ReactNode }>) {
	return (
		<Link
			to="/admin/kependudukan/peristiwa/$id"
			params={{ id }}
			target="_blank"
			rel="noopener"
			title="Buka di tab baru"
			className="font-medium underline underline-offset-4"
		>
			{children}
		</Link>
	);
}

/** The form of one dated change, with its bar at the bottom of the window. */
export function ChangeForm({
	of,
	buttons,
	after,
	onKeyDown = enterGoesOn,
	children,
}: Readonly<{
	of: ChangeFormState;
	/** Beside "Simpan". */
	buttons?: ReactNode;
	/** Below the bar. */
	after?: ReactNode;
	onKeyDown?: (event: KeyboardEvent<HTMLFormElement>) => void;
	children: ReactNode;
}>) {
	return (
		<form
			ref={of.form}
			noValidate
			autoComplete="off"
			onSubmit={of.submit}
			onKeyDown={onKeyDown}
			className="@container flex flex-1 flex-col gap-5"
		>
			{of.errors.family ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{messageFor(of.errors.family)}
				</p>
			) : null}
			{/* What is typed while it is being saved would be lost. */}
			<div inert={of.pending} className="grid gap-5">
				{children}
			</div>
			<WhatIsFinal />
			<FormBar
				className="mt-0 mb-0 md:mb-0"
				// Leaving a field can put a line under it or take one away, and the
				// bar would move under the mouse between press and release.
				onMouseDown={(event) => event.preventDefault()}
			>
				<SaveButton pending={of.pending} />
				{buttons}
				<ChangeFailure of={of} />
			</FormBar>
			{after ? <div inert={of.pending}>{after}</div> : null}
			{of.guard}
		</form>
	);
}

/** What cannot be taken back once the change is saved (D-73, D-78). */
export function WhatIsFinal() {
	const status = useGetPopulationStatus();
	return (
		<p className="max-w-prose text-sm/relaxed text-muted-foreground">
			Setelah disimpan, catatan ini tidak dapat diubah lagi, hanya dapat
			dibatalkan dengan alasan.
			{status.data?.can_undo
				? " Penguncian data awal juga tidak dapat dibatalkan lagi."
				: null}
		</p>
	);
}

/** Why the change is not saved, with a way to the one it runs into. */
export function ChangeFailure({ of }: Readonly<{ of: ChangeFormState }>) {
	if (!of.failure) return null;
	return (
		<p
			role="alert"
			className="text-sm/relaxed text-destructive max-sm:order-first max-sm:w-full"
		>
			{of.failure}
			{of.inTheWay ? (
				<>
					{" "}
					<ChangeLink id={of.inTheWay}>Lihat catatan itu</ChangeLink>
				</>
			) : null}
		</p>
	);
}
