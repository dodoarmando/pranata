import { createFileRoute, useRouteContext } from "@tanstack/react-router";
import { useState } from "react";
import {
	CategoryListDialog,
	CONTACT_CATEGORY_HOOKS,
} from "@/admin/content/category-list-dialog";
import {
	ContactDialog,
	type ContactTarget,
} from "@/admin/content/contact-dialog";
import {
	ContentListScreen,
	type ContentTab,
	statusColumn,
} from "@/admin/content/content-list";
import { useDocumentTitle } from "@/admin/document-title";
import { can } from "@/lib/permissions";
import { tabSearch } from "@/lib/tab-search";

export const Route = createFileRoute("/admin/situs/kontak")({
	validateSearch: tabSearch,
	component: ContactList,
});

// The counts by status are those of every contact; the tabs only filter.
const TABS: ContentTab[] = [
	{ value: "all", label: "Semua", params: {} },
	{ value: "draft", label: "Draf", params: { status: "draft" } },
	{ value: "submitted", label: "Diajukan", params: { status: "submitted" } },
	{ value: "published", label: "Terbit", params: { status: "published" } },
];

function ContactList() {
	useDocumentTitle("Kontak penting");
	const { session } = useRouteContext({ from: "/admin" });
	const [target, setTarget] = useState<ContactTarget | null>(null);
	const canManage = can(session, "content.publish");

	return (
		<>
			<ContentListScreen
				kind="important_contact"
				title="Kontak penting"
				description="Nomor telepon yang mungkin dibutuhkan warga, dikelompokkan per kategori."
				newLabel="Tambah kontak"
				onNew={() => setTarget("new")}
				tabs={TABS}
				toolbar={
					canManage ? (
						<CategoryListDialog
							title="Kelola kategori kontak"
							hooks={CONTACT_CATEGORY_HOOKS}
							label="Kelola kategori kontak"
						/>
					) : null
				}
				columns={[
					{
						header: "Nama",
						cell: (item, { link }) => (
							<span className="font-medium">{link(item.title)}</span>
						),
					},
					{ header: "Kategori", cell: (item) => item.category?.name ?? "—" },
					{ header: "Telepon", cell: (item) => item.phone ?? "—" },
					statusColumn,
				]}
				onOpen={(item) => setTarget({ id: item.id })}
			/>
			<ContactDialog
				target={target}
				onClose={() => setTarget(null)}
				onOpenItem={(id) => setTarget({ id })}
			/>
		</>
	);
}
