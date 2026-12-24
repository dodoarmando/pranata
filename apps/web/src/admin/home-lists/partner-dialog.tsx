import { useState } from "react";
import { toast } from "sonner";
import { failureMessage, fieldMessages } from "@/admin/home-lists/shared";
import { SaveButton } from "@/admin/page";
import type { MediaRef, Partner } from "@/api/generated/model";
import {
	useCreatePartner,
	useUpdatePartner,
} from "@/api/generated/partners/partners";
import { ImageUpload } from "@/components/image-upload";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { pickVariant } from "@/lib/media";

const NAME_MAX = 100;
const URL_MAX = 500;

// What the dialog edits: a new Partner, or the saved one.
export type PartnerTarget = "new" | Partner;

export function PartnerDialog({
	target,
	onClose,
	onSaved,
}: Readonly<{
	target: PartnerTarget | null;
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
					<PartnerForm
						// A fresh form for every Partner, so nothing carries over.
						key={target === "new" ? "new" : target.id}
						partner={target === "new" ? null : target}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function PartnerForm({
	partner,
	onClose,
	onSaved,
}: Readonly<{
	partner: Partner | null;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	const create = useCreatePartner();
	const update = useUpdatePartner();
	const [name, setName] = useState(partner?.name ?? "");
	const [url, setUrl] = useState(partner?.url ?? "");
	const [logo, setLogo] = useState<MediaRef | null>(partner?.logo ?? null);
	const [errors, setErrors] = useState<Record<string, string>>({});
	const [failure, setFailure] = useState<string | null>(null);
	const pending = create.isPending || update.isPending;
	const incomplete = name.trim() === "" || logo === null;
	const preview = logo ? pickVariant(logo.variants, 480) : undefined;

	async function save() {
		if (!logo || incomplete || pending) return;
		setErrors({});
		setFailure(null);
		const data = {
			name: name.trim(),
			logo_asset_id: logo.id,
			url: url.trim() === "" ? null : url.trim(),
		};
		try {
			if (partner) await update.mutateAsync({ id: partner.id, data });
			else await create.mutateAsync({ data });
		} catch (error) {
			const fields = fieldMessages(error);
			setErrors(fields);
			if (Object.keys(fields).length === 0) setFailure(failureMessage(error));
			return;
		}
		toast.success("Mitra disimpan.");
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
				<DialogTitle>{partner ? "Ubah mitra" : "Tambah mitra"}</DialogTitle>
				<DialogDescription>
					Logo dan nama tampil di jalur mitra beranda.
				</DialogDescription>
			</DialogHeader>
			<Field data-invalid={errors.name ? true : undefined}>
				<FieldLabel htmlFor="partner-name">Nama mitra</FieldLabel>
				<Input
					id="partner-name"
					maxLength={NAME_MAX}
					autoComplete="off"
					value={name}
					aria-invalid={errors.name ? true : undefined}
					onChange={(event) => setName(event.target.value)}
				/>
				{errors.name ? (
					<FieldError role="alert">{errors.name}</FieldError>
				) : null}
			</Field>
			<div className="grid gap-2">
				<span className="text-sm/relaxed font-medium">Logo</span>
				{preview ? (
					<img
						src={preview.url}
						alt={`Logo ${name.trim() || "mitra"}`}
						className="max-h-24 w-auto max-w-full self-start rounded-lg border bg-muted/40 object-contain p-2"
					/>
				) : null}
				<ImageUpload
					multiple={false}
					label={logo ? "Ganti logo" : "Pilih logo"}
					onUploaded={(asset) =>
						setLogo({ id: asset.id, variants: asset.variants })
					}
				/>
			</div>
			<Field data-invalid={errors.url ? true : undefined}>
				<FieldLabel htmlFor="partner-url">Situs web (opsional)</FieldLabel>
				<Input
					id="partner-url"
					type="text"
					inputMode="url"
					maxLength={URL_MAX}
					autoComplete="off"
					placeholder="https://"
					value={url}
					aria-invalid={errors.url ? true : undefined}
					onChange={(event) => setUrl(event.target.value)}
				/>
				{errors.url ? <FieldError role="alert">{errors.url}</FieldError> : null}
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
				<SaveButton pending={pending} disabled={incomplete} />
			</DialogFooter>
		</form>
	);
}
