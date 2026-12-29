import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute, Link } from "@tanstack/react-router";
import { PlusIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { Empty, RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { onlyBeforeLock } from "@/admin/population/baseline-guard";
import { FamilyTable } from "@/admin/population/family-list";
import { refreshPopulation } from "@/admin/population/forget";
import { RtName, RtSummary, useRt } from "@/admin/population/place-picker";
import { PrintButton } from "@/admin/population/print-dialog";
import { missingText } from "@/admin/population/progress-table";
import { PopulationScreen } from "@/admin/population/screen";
import { useCanChange } from "@/admin/population/use-can-change";
import type { RtProgress } from "@/api/generated/model";
import {
	printCheckList,
	useListRtFamilies,
	useSetRtCheck,
} from "@/api/generated/population/population";
import { Button, ButtonLink } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { formatAuditTime } from "@/lib/audit-time";

export const Route = createFileRoute("/admin/kependudukan/data-awal/rt/$rtId/")(
	{ beforeLoad: onlyBeforeLock, component: RtScreen },
);

function RtScreen() {
	useDocumentTitle("Keluarga per RT");
	const { rtId } = Route.useParams();
	const canChange = useCanChange();
	return (
		<PopulationScreen
			title={<RtName rtId={rtId} />}
			description={<RtSummary rtId={rtId} />}
			permission="resident.read"
			actions={
				<>
					<PrintButton
						label="Cetak daftar periksa"
						print={(paper) => printCheckList(rtId, { paper })}
					/>
					{canChange ? (
						<ButtonLink
							render={
								<Link
									to="/admin/kependudukan/data-awal/rt/$rtId/baru"
									params={{ rtId }}
								/>
							}
						>
							<PlusIcon data-icon="inline-start" />
							Tambah keluarga
						</ButtonLink>
					) : null}
				</>
			}
		>
			<Families key={rtId} rtId={rtId} canWrite={canChange} />
		</PopulationScreen>
	);
}

function Families({
	rtId,
	canWrite,
}: Readonly<{ rtId: string; canWrite: boolean }>) {
	const families = useListRtFamilies(rtId);
	const { rt } = useRt(rtId);

	if (families.isError && !families.data) {
		return <PageError>{errorMessage(families.error)}</PageError>;
	}
	if (!families.data) return <PageLoading />;
	if (families.data.length === 0) {
		return <Empty>Belum ada keluarga di RT ini.</Empty>;
	}

	return (
		<>
			{families.isRefetchError ? (
				<RefreshFailed onRetry={() => void families.refetch()} />
			) : null}
			{rt ? <CheckTick rt={rt} canWrite={canWrite} /> : null}
			<FamilyTable rows={families.data} />
		</>
	);
}

// What is still missing in the RT, and the tick that its head has marked the
// printed list (D-77).
function CheckTick({
	rt,
	canWrite,
}: Readonly<{ rt: RtProgress; canWrite: boolean }>) {
	const client = useQueryClient();
	const timeZone = useTimeZone();
	const check = useSetRtCheck();
	const missing = missingText(rt.missing);
	const { checked_at: checkedAt } = rt;
	const [clearing, setClearing] = useState(false);

	async function tick(checked: boolean) {
		try {
			await check.mutateAsync({ id: rt.place.rt_id, data: { checked } });
			toast.success(
				checked ? "RT ditandai sudah diperiksa." : "Tanda diperiksa dicabut.",
			);
		} catch (error) {
			toast.error(errorMessage(error));
		}
		refreshPopulation(client);
	}

	return (
		<div className="grid gap-3 rounded-lg border bg-card p-4 text-sm/relaxed">
			<p>
				{missing ? (
					<>Belum lengkap: {missing}.</>
				) : (
					"Semua isian yang wajib sudah lengkap."
				)}
			</p>
			<div className="flex flex-wrap items-center gap-x-4 gap-y-2">
				<Label className="gap-2.5">
					<Checkbox
						checked={Boolean(checkedAt)}
						disabled={!canWrite || check.isPending}
						onCheckedChange={(checked) =>
							checked ? void tick(true) : setClearing(true)
						}
					/>
					Sudah diperiksa ketua RT
				</Label>
				{checkedAt ? (
					<span className="text-muted-foreground">
						{formatAuditTime(checkedAt, timeZone)}
					</span>
				) : null}
			</div>
			{checkedAt && rt.changed_since_check ? (
				<div className="flex flex-wrap items-center gap-x-4 gap-y-2">
					<p className="text-warning">
						Data RT ini berubah sejak diperiksa. Tunjukkan perubahannya kepada
						ketua RT.
					</p>
					{canWrite ? (
						<Button
							type="button"
							variant="outline"
							size="sm"
							disabled={check.isPending}
							onClick={() => void tick(true)}
						>
							Tandai diperiksa lagi
						</Button>
					) : null}
				</div>
			) : null}
			<Dialog open={clearing} onOpenChange={setClearing}>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>Cabut tanda sudah diperiksa?</DialogTitle>
						<DialogDescription>
							Waktu pemeriksaannya ikut hilang dan tidak dapat dikembalikan.
						</DialogDescription>
					</DialogHeader>
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							onClick={() => setClearing(false)}
						>
							Batal
						</Button>
						<Button
							type="button"
							variant="destructive"
							onClick={() => {
								setClearing(false);
								void tick(false);
							}}
						>
							Cabut tanda
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</div>
	);
}
