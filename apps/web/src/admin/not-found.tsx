import { Link } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { AdminPage } from "@/admin/page";
import { ButtonLink } from "@/components/ui/button";

// The admin's 404: an address under /admin that no screen answers. Like the
// error screen it renders no landmark of its own, so it sits inside the
// admin layout's main.
export const NOT_FOUND_TITLE = "Halaman tidak ditemukan";

export function AdminNotFound() {
	useDocumentTitle(NOT_FOUND_TITLE);
	return (
		<AdminPage
			title={NOT_FOUND_TITLE}
			description="Alamat ini tidak ada di admin desa. Periksa kembali alamatnya, atau buka menu di samping."
		>
			<div>
				<ButtonLink render={<Link to="/admin" />}>Kembali ke dasbor</ButtonLink>
			</div>
		</AdminPage>
	);
}
