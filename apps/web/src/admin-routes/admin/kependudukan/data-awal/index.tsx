import { createFileRoute, Link, useRouteContext } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { ProgressTable } from "@/admin/population/progress-table";
import { PopulationScreen } from "@/admin/population/screen";
import { useGetPopulationProgress } from "@/api/generated/population/population";
import { ButtonLink } from "@/components/ui/button";
import { can } from "@/lib/permissions";

export const Route = createFileRoute("/admin/kependudukan/data-awal/")({
	component: () => {
		useDocumentTitle("Data awal");
		return (
			<PopulationScreen
				title="Data awal"
				description="Catat setiap keluarga dari kartu keluarganya, satu RT demi satu RT. Lalu cetak daftar periksa dan minta ketua RT memeriksanya."
				permission="resident.read"
			>
				<ProgressPage />
			</PopulationScreen>
		);
	},
});

function ProgressPage() {
	const progress = useGetPopulationProgress();
	if (progress.isError && !progress.data) {
		return <PageError>{errorMessage(progress.error)}</PageError>;
	}
	if (!progress.data) return <PageLoading />;
	const { rts, families, residents } = progress.data;
	if (rts.length === 0) return <NoRts />;
	// Only an RT with Families is checked (D-78).
	const filled = rts.filter((rt) => rt.families > 0);
	const checked = filled.filter((rt) => rt.checked_at).length;
	return (
		<>
			{progress.isRefetchError ? (
				<RefreshFailed onRetry={() => void progress.refetch()} />
			) : null}
			<p className="text-sm/relaxed">
				Seluruh desa: {families} KK, {residents} jiwa.
				{filled.length > 0
					? ` ${checked} dari ${filled.length} RT yang berisi sudah diperiksa.`
					: null}
			</p>
			<ProgressTable rts={rts} />
		</>
	);
}

// A Family lives in an RT, so there is nothing to type before there is one.
function NoRts() {
	const { session } = useRouteContext({ from: "/admin" });
	return (
		<div className="grid justify-items-center gap-3 rounded-lg border border-dashed p-6 text-center text-sm/relaxed">
			<p className="text-muted-foreground">
				Isi RW dan RT di menu Wilayah dulu
			</p>
			{can(session, "village.manage") ? (
				<ButtonLink render={<Link to="/admin/desa/wilayah" />}>
					Buka Wilayah
				</ButtonLink>
			) : null}
		</div>
	);
}
