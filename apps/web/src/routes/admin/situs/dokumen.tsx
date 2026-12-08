import { createFileRoute } from "@tanstack/react-router";
import { useState } from "react";
import {
	ContentListScreen,
	type ContentTab,
	statusColumn,
	titleColumn,
} from "@/admin/content/content-list";
import {
	DocumentDialog,
	type DocumentTarget,
} from "@/admin/content/document-dialog";
import { useDocumentTitle } from "@/admin/document-title";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { DOCUMENT_TYPE_LABELS, formatBytes } from "@/lib/document-types";
import { tabSearch } from "@/lib/tab-search";

export const Route = createFileRoute("/admin/situs/dokumen")({
	validateSearch: tabSearch,
	component: DocumentList,
});

const TABS: ContentTab[] = [
	{ value: "all", label: "Semua", params: {} },
	{ value: "published", label: "Terbit", params: { status: "published" } },
	{ value: "draft", label: "Draf", params: { status: "draft" } },
	{ value: "submitted", label: "Diajukan", params: { status: "submitted" } },
];

const ANY_YEAR = "all";
const FIRST_YEARS = 6;

// The current fiscal year and the years before it, newest first.
function yearItems() {
	const now = new Date().getFullYear();
	return [
		{ value: ANY_YEAR, label: "Semua tahun" },
		...Array.from({ length: FIRST_YEARS }, (_, index) => {
			const year = String(now + 1 - index);
			return { value: year, label: year };
		}),
	];
}

function DocumentList() {
	useDocumentTitle("Dokumen transparansi");
	const [target, setTarget] = useState<DocumentTarget | null>(null);
	const [year, setYear] = useState(ANY_YEAR);
	const items = yearItems();

	return (
		<>
			<ContentListScreen
				kind="transparency_document"
				title="Dokumen transparansi"
				description="Dokumen anggaran dan perencanaan resmi per tahun anggaran."
				newLabel="Unggah dokumen"
				onNew={() => setTarget("new")}
				tabs={TABS}
				params={year === ANY_YEAR ? {} : { year: Number(year) }}
				toolbar={
					<Select
						items={items}
						value={year}
						onValueChange={(value) => value && setYear(value)}
					>
						<SelectTrigger aria-label="Tahun anggaran" className="w-40">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{items.map((option) => (
								<SelectItem key={option.value} value={option.value}>
									{option.label}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				}
				columns={[
					titleColumn(),
					{
						header: "Jenis",
						cell: (item) =>
							item.document_type
								? DOCUMENT_TYPE_LABELS[item.document_type]
								: "—",
					},
					{
						header: "Tahun anggaran",
						cell: (item) => item.fiscal_year ?? "—",
					},
					{
						header: "Berkas",
						cell: (item) =>
							item.file_bytes == null ? "—" : formatBytes(item.file_bytes),
					},
					statusColumn,
				]}
				onOpen={(item) => setTarget({ id: item.id })}
			/>
			<DocumentDialog
				target={target}
				onClose={() => setTarget(null)}
				onOpenItem={(id) => setTarget({ id })}
			/>
		</>
	);
}
