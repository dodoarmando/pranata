import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ExternalLinkIcon, PrinterIcon } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { actionMessage } from "@/admin/government/error-message";
import {
	type SignerIds,
	useSignerFields,
} from "@/admin/population/signer-fields";
import { SudoCancelled } from "@/admin/sudo-retry";
import { errorCode } from "@/api/fetcher";
import type { Paper } from "@/api/generated/model";
import { getGetSignersQueryKey } from "@/api/generated/population/population";
import { Button, ButtonLink } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { NativeSelect } from "@/components/ui/native-select";

const PAPERS: { value: Paper; label: string }[] = [
	{ value: "f4", label: "F4 (21,5 × 33 cm)" },
	{ value: "a4", label: "A4 (21 × 29,7 cm)" },
];

export function PaperField({
	id,
	value,
	disabled,
	onChange,
}: Readonly<{
	id: string;
	value: Paper;
	disabled: boolean;
	onChange: (paper: Paper) => void;
}>) {
	return (
		<Field>
			<FieldLabel htmlFor={id}>Kertas</FieldLabel>
			<NativeSelect
				id={id}
				value={value}
				disabled={disabled}
				onChange={(event) => onChange(event.target.value as Paper)}
			>
				{PAPERS.map(({ value, label }) => (
					<option key={value} value={value}>
						{label}
					</option>
				))}
			</NativeSelect>
		</Field>
	);
}

// An address for the PDF, which only this tab knows and which dies with the
// dialog.
function useBlobUrl(blob: Blob | undefined): string | null {
	const [url, setUrl] = useState<string | null>(null);
	useEffect(() => {
		if (!blob) return;
		const made = URL.createObjectURL(blob);
		setUrl(made);
		return () => {
			URL.revokeObjectURL(made);
			setUrl(null);
		};
	}, [blob]);
	return url;
}

const focusOnMount = (element: HTMLElement | null) => element?.focus();

/** What a print's own fields get from the dialog. */
export interface PrintForm {
	/** The PDF is being made, so nothing may change. */
	busy: boolean;
	/** A field changed: the PDF made before is of no use. */
	changed: () => void;
}

/**
 * A button that asks for the paper, and for a book for its signers, has the PDF
 * made, and then links to it. A link, because a browser blocks a window that
 * opens after a wait.
 */
export function PrintButton({
	label,
	print,
	asks = "paper",
	note,
	children,
	onClose,
}: Readonly<{
	label: string;
	print: (paper: Paper, signers: SignerIds) => Promise<Blob>;
	/** A book is signed; of a stored one nothing can be chosen any more. */
	asks?: "nothing" | "paper" | "paper and signers";
	/** What the User has to know before they print. */
	note?: string;
	/** What else the print asks for, above the paper. */
	children?: (form: PrintForm) => ReactNode;
	onClose?: () => void;
}>) {
	const [open, setOpen] = useState(false);
	const [paper, setPaper] = useState<Paper>("f4");
	const client = useQueryClient();
	const pdf = useMutation({
		mutationFn: () => print(paper, signers.ids ?? {}),
		onError: (error) => {
			// Who was chosen holds their Position no longer: read who does.
			if (errorCode(error) === "signer_inactive") {
				void client.invalidateQueries({ queryKey: getGetSignersQueryKey() });
			}
		},
		// Offline it fails at once, instead of waiting without a word.
		networkMode: "always",
		// It holds people's data: nothing keeps it once the dialog is closed.
		gcTime: 0,
	});
	const signers = useSignerFields({
		enabled: open && asks === "paper and signers",
		disabled: pdf.isPending,
		onChange: () => pdf.reset(),
	});
	const url = useBlobUrl(open ? pdf.data : undefined);
	// A User who closes the Sudo dialog changed their mind: nothing failed.
	const failed = pdf.isError && !(pdf.error instanceof SudoCancelled);

	function close() {
		setOpen(false);
		pdf.reset();
		onClose?.();
	}

	return (
		<>
			<Button type="button" variant="outline" onClick={() => setOpen(true)}>
				<PrinterIcon data-icon="inline-start" />
				{label}
			</Button>
			<Dialog
				open={open}
				onOpenChange={(next) => (next ? setOpen(true) : close())}
			>
				<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto">
					<form
						className="grid gap-4"
						onSubmit={(event) => {
							event.preventDefault();
							if (!pdf.isPending && !url && signers.ids) pdf.mutate();
						}}
					>
						<DialogHeader>
							<DialogTitle className="pr-8">{label}</DialogTitle>
							<DialogDescription>
								{url
									? "PDF siap. Buka, lalu cetak dari sana."
									: (note ?? "Pilih kertas yang ada di printer.")}
							</DialogDescription>
						</DialogHeader>
						{children?.({ busy: pdf.isPending, changed: () => pdf.reset() })}
						{asks === "nothing" ? null : (
							<PaperField
								id="print-paper"
								value={paper}
								disabled={pdf.isPending}
								onChange={(chosen) => {
									setPaper(chosen);
									pdf.reset();
								}}
							/>
						)}
						{signers.fields}
						{failed ? (
							<p role="alert" className="text-destructive">
								{actionMessage(pdf.error)}
							</p>
						) : null}
						<DialogFooter>
							<Button type="button" variant="outline" onClick={close}>
								Tutup
							</Button>
							{url ? (
								<ButtonLink
									key="open"
									ref={focusOnMount}
									href={url}
									target="_blank"
									rel="noopener"
								>
									<ExternalLinkIcon data-icon="inline-start" />
									Buka PDF
								</ButtonLink>
							) : (
								<Button
									key="make"
									type="submit"
									disabled={pdf.isPending || !signers.ids}
								>
									{pdf.isPending ? "Menyiapkan…" : "Siapkan PDF"}
								</Button>
							)}
						</DialogFooter>
					</form>
				</DialogContent>
			</Dialog>
		</>
	);
}
