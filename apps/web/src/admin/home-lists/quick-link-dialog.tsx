import { useState } from "react";
import { toast } from "sonner";
import { failureMessage, fieldMessages } from "@/admin/home-lists/shared";
import { SiteAddressInput } from "@/admin/site-address-input";
import type { QuickLink } from "@/api/generated/model";
import {
	useCreateQuickLink,
	useUpdateQuickLink,
} from "@/api/generated/quick-links/quick-links";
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
	Field,
	FieldDescription,
	FieldError,
	FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";

const LABEL_MAX = 30;
const TARGET_MAX = 200;

// What the dialog edits: a new Quick Link, or the saved one.
export type QuickLinkTarget = "new" | QuickLink;

export function QuickLinkDialog({
	target,
	onClose,
	onSaved,
}: Readonly<{
	target: QuickLinkTarget | null;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	return (
		<Dialog
			open={target !== null}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
		>
			<DialogContent>
				{target ? (
					<QuickLinkForm
						key={target === "new" ? "new" : target.id}
						link={target === "new" ? null : target}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function QuickLinkForm({
	link,
	onClose,
	onSaved,
}: Readonly<{
	link: QuickLink | null;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	const create = useCreateQuickLink();
	const update = useUpdateQuickLink();
	const [label, setLabel] = useState(link?.label ?? "");
	const [destination, setDestination] = useState(link?.target ?? "");
	const [errors, setErrors] = useState<Record<string, string>>({});
	const [failure, setFailure] = useState<string | null>(null);
	const pending = create.isPending || update.isPending;
	const incomplete = label.trim() === "" || destination.trim() === "";

	async function save() {
		if (incomplete || pending) return;
		setErrors({});
		setFailure(null);
		const data = { label: label.trim(), target: destination.trim() };
		try {
			if (link) await update.mutateAsync({ id: link.id, data });
			else await create.mutateAsync({ data });
		} catch (error) {
			const fields = fieldMessages(error);
			setErrors(fields);
			if (Object.keys(fields).length === 0) setFailure(failureMessage(error));
			return;
		}
		toast.success("Tautan cepat disimpan.");
		await onSaved();
		onClose();
	}

	return (
		<form
			className="grid gap-4"
			onSubmit={(event) => {
				event.preventDefault();
				void save();
			}}
		>
			<DialogHeader>
				<DialogTitle>
					{link ? "Ubah tautan cepat" : "Tambah tautan cepat"}
				</DialogTitle>
				<DialogDescription>
					Pintasan di bawah kotak pencarian beranda.
				</DialogDescription>
			</DialogHeader>
			<Field data-invalid={errors.label ? true : undefined}>
				<FieldLabel htmlFor="quick-link-label">Teks</FieldLabel>
				<Input
					id="quick-link-label"
					maxLength={LABEL_MAX}
					autoComplete="off"
					value={label}
					aria-invalid={errors.label ? true : undefined}
					onChange={(event) => setLabel(event.target.value)}
				/>
				{errors.label ? (
					<FieldError role="alert">{errors.label}</FieldError>
				) : null}
			</Field>
			<Field data-invalid={errors.target ? true : undefined}>
				<FieldLabel htmlFor="quick-link-target">Tujuan</FieldLabel>
				<SiteAddressInput
					id="quick-link-target"
					maxLength={TARGET_MAX}
					placeholder="Pilih halaman"
					aria-describedby="quick-link-target-hint"
					value={destination}
					aria-invalid={errors.target ? true : undefined}
					onValue={setDestination}
				/>
				<FieldDescription id="quick-link-target-hint">
					Klik kolom ini untuk memilih halaman di situs desa.
				</FieldDescription>
				{errors.target ? (
					<FieldError role="alert">{errors.target}</FieldError>
				) : null}
			</Field>
			{failure ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{failure}
				</p>
			) : null}
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<Button type="submit" disabled={incomplete || pending}>
					{pending ? "Menyimpan…" : "Simpan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
