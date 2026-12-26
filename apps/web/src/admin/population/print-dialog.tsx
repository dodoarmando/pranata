import { useMutation } from "@tanstack/react-query";
import { ExternalLinkIcon, PrinterIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { errorMessage } from "@/admin/government/error-message";
import type { Paper } from "@/api/generated/model";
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

/**
 * A button that asks for the paper, has the PDF made, and then links to it.
 * A link, because a browser blocks a window that opens after a wait.
 */
export function PrintButton({
	label,
	print,
}: Readonly<{ label: string; print: (paper: Paper) => Promise<Blob> }>) {
	const [open, setOpen] = useState(false);
	const [paper, setPaper] = useState<Paper>("f4");
	const pdf = useMutation({
		mutationFn: print,
		// Offline it fails at once, instead of waiting without a word.
		networkMode: "always",
		// It holds people's data: nothing keeps it once the dialog is closed.
		gcTime: 0,
	});
	const url = useBlobUrl(open ? pdf.data : undefined);

	function close() {
		setOpen(false);
		pdf.reset();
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
				<DialogContent>
					<DialogHeader>
						<DialogTitle>{label}</DialogTitle>
						<DialogDescription>
							{url
								? "PDF siap. Buka, lalu cetak dari sana."
								: "Pilih kertas yang ada di printer."}
						</DialogDescription>
					</DialogHeader>
					<Field>
						<FieldLabel htmlFor="print-paper">Kertas</FieldLabel>
						<NativeSelect
							id="print-paper"
							value={paper}
							disabled={pdf.isPending}
							onChange={(event) => {
								setPaper(event.target.value as Paper);
								pdf.reset();
							}}
						>
							{PAPERS.map(({ value, label }) => (
								<option key={value} value={value}>
									{label}
								</option>
							))}
						</NativeSelect>
					</Field>
					{pdf.isError ? (
						<p role="alert" className="text-destructive">
							{errorMessage(pdf.error)}
						</p>
					) : null}
					<DialogFooter>
						<Button type="button" variant="outline" onClick={close}>
							Tutup
						</Button>
						{url ? (
							<ButtonLink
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
								type="button"
								disabled={pdf.isPending}
								onClick={() => pdf.mutate(paper)}
							>
								{pdf.isPending ? "Menyiapkan…" : "Siapkan PDF"}
							</Button>
						)}
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</>
	);
}
