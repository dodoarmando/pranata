import { createFileRoute } from "@tanstack/react-router";
import {
	ContentListScreen,
	firstPublishedColumn,
	statusColumn,
	titleColumn,
} from "@/admin/content/content-list";
import { useDocumentTitle } from "@/admin/document-title";
import { Badge } from "@/components/ui/badge";
import { tabSearch } from "@/lib/tab-search";

export const Route = createFileRoute("/admin/situs/berita/")({
	validateSearch: tabSearch,
	component: NewsList,
});

function NewsList() {
	useDocumentTitle("Berita");
	return (
		<ContentListScreen
			kind="news_post"
			title="Berita"
			description="Kabar bertanggal di situs, masing-masing dalam satu kategori."
			newLabel="Tulis berita"
			newTo="/admin/situs/berita/baru"
			columns={[
				titleColumn(),
				{
					header: "Kategori",
					cell: (item) =>
						item.category ? (
							<Badge variant="outline">{item.category.name}</Badge>
						) : (
							"—"
						),
				},
				statusColumn,
				firstPublishedColumn,
			]}
			rowTo={(id) => `/admin/situs/berita/${id}`}
		/>
	);
}
