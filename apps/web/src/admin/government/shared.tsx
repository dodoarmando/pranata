import { MoreHorizontalIcon } from "lucide-react";
import { toast } from "sonner";
import { initials } from "@/admin/session";
import type { MediaRef, OfficialRef } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { errorMessage } from "./error-message";

function photoUrl(photo: MediaRef | null | undefined): string | null {
	const variants = [...(photo?.variants ?? [])].sort(
		(a, b) => a.width - b.width,
	);
	return (variants.find((v) => v.width >= 96) ?? variants.at(-1))?.url ?? null;
}

export function Avatar({
	name,
	photo,
}: Readonly<{ name: string; photo?: MediaRef | null }>) {
	const url = photoUrl(photo);
	return url ? (
		<img
			src={url}
			alt=""
			className="size-8 shrink-0 rounded-lg object-cover"
			width={32}
			height={32}
		/>
	) : (
		<span
			aria-hidden="true"
			className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted text-xs font-medium"
		>
			{initials(name)}
		</span>
	);
}

export function OfficialCell({
	official,
}: Readonly<{ official: OfficialRef }>) {
	return (
		<div className="flex items-center gap-3">
			<Avatar name={official.name} photo={official.photo} />
			<span className="grid leading-tight">
				<span className="font-medium">{official.name}</span>
				<span className="text-xs text-muted-foreground">
					{official.nipd ? `NIPD ${official.nipd}` : "Tanpa NIPD"}
				</span>
			</span>
		</div>
	);
}

export function RowMenu({
	label,
	children,
}: Readonly<{ label: string; children: React.ReactNode }>) {
	return (
		<DropdownMenu>
			<DropdownMenuTrigger
				render={
					<Button
						type="button"
						variant="ghost"
						size="icon"
						aria-label={label}
					/>
				}
			>
				<MoreHorizontalIcon aria-hidden="true" />
			</DropdownMenuTrigger>
			<DropdownMenuContent align="end">{children}</DropdownMenuContent>
		</DropdownMenu>
	);
}

export function Empty({ children }: Readonly<{ children: React.ReactNode }>) {
	return (
		<p className="rounded-lg border border-dashed p-6 text-center text-sm text-muted-foreground">
			{children}
		</p>
	);
}

/**
 * A save went through but reloading the list failed: the list on screen is
 * what it was before the save, so say so and offer another try.
 */
export function RefreshFailed({ onRetry }: Readonly<{ onRetry: () => void }>) {
	return (
		<div
			role="alert"
			className="flex flex-wrap items-center gap-3 rounded-lg border border-destructive/40 p-3 text-sm"
		>
			<span className="text-destructive">Daftar gagal dimuat ulang.</span>
			<Button type="button" variant="outline" size="sm" onClick={onRetry}>
				Muat ulang
			</Button>
		</div>
	);
}

/** Runs a mutation, toasts the outcome, then refreshes whatever it changed. */
export function useRunAction(onChanged: () => Promise<unknown>) {
	return async (action: () => Promise<unknown>, done: string) => {
		try {
			await action();
			toast.success(done);
		} catch (error) {
			toast.error(errorMessage(error));
		}
		await onChanged();
	};
}

/** "Nonaktifkan" or "Aktifkan kembali", whichever applies to the row. */
export function ActiveToggleItem({
	isActive,
	onDeactivate,
	onReactivate,
}: Readonly<{
	isActive: boolean;
	onDeactivate: () => void;
	onReactivate: () => void;
}>) {
	return isActive ? (
		<DropdownMenuItem onClick={onDeactivate}>Nonaktifkan</DropdownMenuItem>
	) : (
		<DropdownMenuItem onClick={onReactivate}>Aktifkan kembali</DropdownMenuItem>
	);
}
