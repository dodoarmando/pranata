import { useDocumentTitle } from "@/admin/document-title";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

// The admin's error screen: a route under /admin failed to load or render.
// It renders no landmark of its own, so it fits both in place of the whole
// admin (the session check failed) and inside the admin layout's main.
export function AdminRouteError() {
	useDocumentTitle("Terjadi kesalahan");
	return (
		<div className="mx-auto grid w-full max-w-lg gap-4 p-6">
			<Alert variant="destructive">
				<AlertTitle>Terjadi kesalahan saat memuat halaman ini.</AlertTitle>
				<AlertDescription>
					Coba muat ulang halaman. Bila masih gagal, coba lagi beberapa saat
					lagi.
				</AlertDescription>
			</Alert>
			<div>
				<Button type="button" onClick={() => window.location.reload()}>
					Muat ulang
				</Button>
			</div>
		</div>
	);
}
