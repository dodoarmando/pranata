import { createFileRoute, Link, useRouteContext } from "@tanstack/react-router";
import { FileUpIcon } from "lucide-react";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { onlyBeforeLock } from "@/admin/population/baseline-guard";
import { LockPanel } from "@/admin/population/lock-panel";
import { checkCounts, ProgressTable } from "@/admin/population/progress-table";
import { PopulationScreen } from "@/admin/population/screen";
import { useCanChange } from "@/admin/population/use-can-change";
import { useGetPopulationProgress } from "@/api/generated/population/population";
import { ButtonLink } from "@/components/ui/button";
import { can } from "@/lib/permissions";

export const Route = createFileRoute("/admin/kependudukan/data-awal/")({
	beforeLoad: onlyBeforeLock,
	component: () => {
		useDocumentTitle("Data awal");
		const canChange = useCanChange();
		return (
			<PopulationScreen
				title="Data awal"
				description="Catat setiap keluarga dari kartu keluarganya, satu RT demi satu RT. Lalu cetak daftar periksa dan minta ketua RT memeriksanya."
				permission="resident.read"
				actions={
					canChange ? (
						<ButtonLink
							variant="outline"
							render={<Link to="/admin/kependudukan/data-awal/impor" />}
						>
							<FileUpIcon data-icon="inline-start" />
							Impor dari berkas
						</ButtonLink>
					) : null
				}
			>
				<ProgressPage />
			</PopulationScreen>
		);
	},
});

function ProgressPage() {
	const canChange = useCanChange();
	const progress = useGetPopulationProgress();
	if (progress.isError && !progress.data) {
		return <PageError>{errorMessage(progress.error)}</PageError>;
	}
	if (!progress.data) return <PageLoading />;
	const { rts, families, residents } = progress.data;
	if (rts.length === 0) return <NoRts />;
	const { filled, checked, changed } = checkCounts(rts);
	return (
		<>
			{progress.isRefetchError ? (
				<RefreshFailed onRetry={() => void progress.refetch()} />
			) : null}
			<p className="text-sm/relaxed">
				Seluruh desa: {families} KK, {residents} jiwa.
				{filled > 0
					? ` ${checked} dari ${filled} RT yang berisi sudah diperiksa${changed > 0 ? `, ${changed} berubah sejak diperiksa` : ""}.`
					: null}
			</p>
			{canChange ? <LockPanel /> : null}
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
