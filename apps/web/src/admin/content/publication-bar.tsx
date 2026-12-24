import { useQueryClient } from "@tanstack/react-query";
import { useRouteContext } from "@tanstack/react-router";
import { EllipsisIcon } from "lucide-react";
import { type FormEvent, useState } from "react";
import { toast } from "sonner";
import {
	ACTION_LABELS,
	type ExtraActions,
	isTransition,
	type Transition,
	useContentActions,
} from "@/admin/content/content-actions";
import { StatusBadge } from "@/admin/content/status-badge";
import { FormBar } from "@/admin/page";
import { errorCode } from "@/api/fetcher";
import {
	getListContentQueryKey,
	useChangeContentSlug,
} from "@/api/generated/content/content";
import type { ContentSummary } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useIsMobile } from "@/hooks/use-mobile";
import {
	type Action,
	availableActions,
	KIND_LABELS,
	SLUG_PREFIX,
} from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";
import { useUploading } from "@/lib/uploads";

// What the primary button does, first match wins.
const PRIMARY: Action[] = [
	"publish",
	"submit",
	"save",
	"withdraw",
	"unpublish",
];

// The buttons under an editor (D-23): save, move between statuses, delete, and
// the public address. Ajukan and Terbitkan save first when the form is dirty.
// `onSave` saves the form and resolves to the item's new `updated_at`; it
// rejects when the save was refused, which stops the move.
// On a phone it keeps the primary action and a menu (D-06).
export function PublicationBar({
	summary,
	dirty,
	onSave,
	onChanged,
	onDeleted,
	extras,
}: Readonly<{
	summary: ContentSummary;
	dirty: boolean;
	onSave: () => Promise<string>;
	onChanged: (summary: ContentSummary) => void;
	onDeleted: () => void;
	extras?: ExtraActions;
}>) {
	const { session } = useRouteContext({ from: "/admin" });
	const me = session.user;
	const [saving, setSaving] = useState(false);
	const [slugOpen, setSlugOpen] = useState(false);
	const actions = useContentActions({ onChanged, onDeleted });
	const available = availableActions(
		{ status: summary.status, author_id: summary.author.id },
		me,
	);
	const canPublish = me.permissions.includes("content.publish");
	const prefix = SLUG_PREFIX[summary.kind];
	const busy = saving || actions.busy;

	async function save() {
		setSaving(true);
		try {
			await onSave();
		} catch {
			// The editor already reported why.
		} finally {
			setSaving(false);
		}
	}

	async function move(transition: Transition) {
		let token = summary.updated_at;
		if (dirty && (transition === "publish" || transition === "submit")) {
			setSaving(true);
			try {
				token = await onSave();
			} catch {
				return;
			} finally {
				setSaving(false);
			}
		}
		await actions.transition(transition, summary, token);
	}

	function run(action: Action) {
		if (action === "save") void save();
		else if (action === "delete") actions.askDelete(summary);
		else if (isTransition(action)) void move(action);
	}

	const label = (action: Action) =>
		action === "save" && summary.status === "draft"
			? "Simpan draf"
			: ACTION_LABELS[action];
	const primary = PRIMARY.find((action) => available.includes(action));
	const rest = available.filter(
		(action) => action !== primary && action !== "delete",
	);
	const canDelete = available.includes("delete");

	return (
		<FormBar className="justify-between gap-y-3">
			{/* One line, however long the address: the bar covers what is under it. */}
			<div className="flex max-w-full min-w-0 items-center gap-3 text-sm/relaxed max-md:w-full md:order-last">
				<StatusBadge status={summary.status} />
				{dirty ? (
					<span className="shrink-0 font-medium text-warning">
						Belum disimpan
					</span>
				) : null}
				{summary.slug && prefix ? (
					<>
						<span className="min-w-0 truncate text-muted-foreground max-md:flex-1">
							Alamat:{" "}
							{summary.status === "published" ? (
								<a
									href={`/${prefix}/${summary.slug}`}
									target="_blank"
									rel="noopener"
									className="text-foreground underline underline-offset-4"
								>
									/{prefix}/{summary.slug}
								</a>
							) : (
								`/${prefix}/${summary.slug}`
							)}
						</span>
						{canPublish ? (
							<Button
								type="button"
								variant="link"
								size="sm"
								className="h-auto shrink-0 p-0"
								onClick={() => setSlugOpen(true)}
							>
								Ubah alamat
							</Button>
						) : null}
					</>
				) : null}
			</div>

			<ActionRow
				primary={primary}
				rest={rest}
				canDelete={canDelete}
				extras={extras?.actionsFor(summary) ?? []}
				busy={busy}
				label={label}
				onRun={run}
			/>

			{actions.dialog}
			{extras?.dialog}
			{summary.slug && prefix ? (
				<SlugDialog
					open={slugOpen}
					prefix={prefix}
					summary={summary}
					onOpenChange={setSlugOpen}
					onChanged={onChanged}
				/>
			) : null}
		</FormBar>
	);
}

// The buttons of a bar: the primary action, the others beside it (in a menu
// on a phone, where only the primary stays on the bar, D-06) and Hapus.
function ActionRow({
	primary,
	rest,
	canDelete,
	extras = [],
	busy: working,
	label,
	onRun,
}: Readonly<{
	primary: Action | undefined;
	rest: Action[];
	canDelete: boolean;
	extras?: { label: string; run: () => void }[];
	busy: boolean;
	label: (action: Action) => string;
	onRun: (action: Action) => void;
}>) {
	const mobile = useIsMobile();
	const uploading = useUploading();
	const busy = working || uploading;
	const menuItems = mobile ? rest : [];
	if (!primary && !canDelete && extras.length === 0) return null;
	return (
		<div className="flex flex-wrap items-center gap-2 max-md:w-full">
			{primary ? (
				<Button
					type="button"
					size={mobile ? "lg" : "default"}
					className={mobile ? "flex-1" : undefined}
					disabled={busy}
					onClick={() => onRun(primary)}
				>
					{working
						? "Memproses…"
						: uploading
							? "Menunggu foto…"
							: label(primary)}
				</Button>
			) : null}
			{mobile
				? null
				: rest.map((action) => (
						<Button
							key={action}
							type="button"
							variant="outline"
							disabled={busy}
							onClick={() => onRun(action)}
						>
							{label(action)}
						</Button>
					))}
			{mobile
				? null
				: extras.map((extra) => (
						<Button
							key={extra.label}
							type="button"
							variant="outline"
							disabled={busy}
							onClick={extra.run}
						>
							{extra.label}
						</Button>
					))}
			{menuItems.length > 0 || canDelete || (mobile && extras.length > 0) ? (
				<MoreMenu
					disabled={busy}
					items={[
						...menuItems.map((action) => ({
							label: label(action),
							run: () => onRun(action),
						})),
						...(mobile ? extras : []),
					]}
					canDelete={canDelete}
					onDelete={() => onRun("delete")}
				/>
			) : null}
		</div>
	);
}

// The bar of an item that does not exist yet. `onSave` creates it as a Draft;
// `onMove` creates it and then submits or publishes it in the same step.
export function NewContentBar({
	pending,
	canPublish,
	onSave,
	onMove,
}: Readonly<{
	pending: boolean;
	canPublish: boolean;
	onSave: () => Promise<unknown>;
	onMove: (move: "submit" | "publish") => Promise<unknown>;
}>) {
	const [working, setWorking] = useState(false);
	async function run(action: Action) {
		setWorking(true);
		try {
			if (action === "save") await onSave();
			else if (action === "submit" || action === "publish") {
				await onMove(action);
			}
		} catch {
			// The editor already reported why.
		} finally {
			setWorking(false);
		}
	}
	const all: Action[] = canPublish
		? ["publish", "submit", "save"]
		: ["submit", "save"];
	return (
		<FormBar>
			<ActionRow
				primary={all[0]}
				rest={all.slice(1)}
				canDelete={false}
				busy={pending || working}
				label={(action) =>
					action === "save" ? "Simpan draf" : ACTION_LABELS[action]
				}
				onRun={(action) => void run(action)}
			/>
		</FormBar>
	);
}

function MoreMenu({
	items,
	canDelete,
	disabled,
	onDelete,
}: Readonly<{
	items: { label: string; run: () => void }[];
	canDelete: boolean;
	disabled: boolean;
	onDelete: () => void;
}>) {
	return (
		<DropdownMenu>
			<DropdownMenuTrigger
				render={
					<Button
						type="button"
						variant="outline"
						size="icon-lg"
						aria-label="Tindakan lain"
						disabled={disabled}
					/>
				}
			>
				<EllipsisIcon aria-hidden="true" />
			</DropdownMenuTrigger>
			<DropdownMenuContent align="end" side="top" className="min-w-44">
				{items.map((item) => (
					<DropdownMenuItem key={item.label} onClick={item.run}>
						{item.label}
					</DropdownMenuItem>
				))}
				{items.length > 0 && canDelete ? <DropdownMenuSeparator /> : null}
				{canDelete ? (
					<DropdownMenuItem variant="destructive" onClick={onDelete}>
						{ACTION_LABELS.delete}
					</DropdownMenuItem>
				) : null}
			</DropdownMenuContent>
		</DropdownMenu>
	);
}

function SlugDialog({
	open,
	prefix,
	summary,
	onOpenChange,
	onChanged,
}: Readonly<{
	open: boolean;
	prefix: string;
	summary: ContentSummary;
	onOpenChange: (open: boolean) => void;
	onChanged: (summary: ContentSummary) => void;
}>) {
	const queryClient = useQueryClient();
	const change = useChangeContentSlug();
	const [slug, setSlug] = useState(summary.slug ?? "");
	const [error, setError] = useState<string | null>(null);

	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		event.stopPropagation();
		setError(null);
		try {
			const next = await change.mutateAsync({
				id: summary.id,
				data: { slug: slug.trim(), updated_at: summary.updated_at },
			});
			toast.success("Alamat diubah.");
			await queryClient.invalidateQueries({
				queryKey: getListContentQueryKey(),
			});
			onChanged(next);
			onOpenChange(false);
		} catch (cause) {
			setError(messageFor(errorCode(cause) ?? "internal_error"));
		}
	}

	return (
		<Dialog
			open={open}
			onOpenChange={(next) => {
				if (next) {
					setSlug(summary.slug ?? "");
					setError(null);
				}
				onOpenChange(next);
			}}
		>
			<DialogContent>
				<form onSubmit={submit} className="grid gap-4">
					<DialogHeader>
						<DialogTitle>Ubah alamat</DialogTitle>
						<DialogDescription>
							Alamat {KIND_LABELS[summary.kind].toLowerCase()} ini di situs.
						</DialogDescription>
					</DialogHeader>
					<Field data-invalid={error ? true : undefined}>
						<FieldLabel htmlFor="content-slug">Alamat</FieldLabel>
						<div className="flex items-center gap-1">
							<span
								aria-hidden="true"
								className="text-sm/relaxed text-muted-foreground"
							>
								/{prefix}/
							</span>
							<Input
								id="content-slug"
								required
								autoComplete="off"
								autoCapitalize="none"
								spellCheck={false}
								value={slug}
								aria-invalid={error ? true : undefined}
								aria-describedby="content-slug-hint"
								onChange={(event) => setSlug(event.target.value)}
							/>
						</div>
						<FieldDescription id="content-slug-hint">
							Alamat lama tetap diarahkan ke alamat baru.
						</FieldDescription>
						{error ? (
							<p role="alert" className="text-sm/relaxed text-destructive">
								{error}
							</p>
						) : null}
					</Field>
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							onClick={() => onOpenChange(false)}
						>
							Batal
						</Button>
						<Button
							type="submit"
							disabled={change.isPending || slug.trim() === ""}
						>
							{change.isPending ? "Menyimpan…" : "Simpan"}
						</Button>
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}
