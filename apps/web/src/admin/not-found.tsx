import { Link } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { buttonVariants } from "@/components/ui/button";

// The admin's 404: an address under /admin that no screen answers. Like the
// error screen it renders no landmark of its own, so it sits inside the
// admin layout's main.
export function AdminNotFound() {
	useDocumentTitle("Halaman tidak ditemukan");
	return (
		<div className="mx-auto grid w-full max-w-lg gap-4 p-6">
			<Alert>
				<AlertTitle>Halaman tidak ditemukan</AlertTitle>
				<AlertDescription>
					Alamat ini tidak ada di admin desa. Periksa kembali alamatnya, atau
					buka menu di samping.
				</AlertDescription>
			</Alert>
			<div>
				{/* A link styled as a button: Button would give it the button role. */}
				<Link to="/admin" className={buttonVariants()}>
					Kembali ke dasbor
				</Link>
			</div>
		</div>
	);
}
