import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { BooksPage } from "@/admin/population/books-page";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/cetak/")({
	component: () => {
		useDocumentTitle("Cetak buku dan daftar");
		return (
			<PopulationScreen
				title="Cetak buku dan daftar"
				description="Setiap buku dan daftar dibuat sebagai PDF. Buka, lalu cetak dari sana."
				permission="resident.read"
			>
				<BooksPage />
			</PopulationScreen>
		);
	},
});
