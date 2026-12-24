import { useQueryClient } from "@tanstack/react-query";
import { PlusIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { ConfirmDeleteDialog } from "@/admin/apbdes/shared";
import { Empty, RefreshFailed, RowMenu } from "@/admin/government/shared";
import {
	PartnerDialog,
	type PartnerTarget,
} from "@/admin/home-lists/partner-dialog";
import { failureMessage } from "@/admin/home-lists/shared";
import { OrderButtons } from "@/admin/order-buttons";
import { AdminPage, PageError, PageLoading } from "@/admin/page";
import type { Partner } from "@/api/generated/model";
import {
	getListPartnersQueryKey,
	useDeletePartner,
	useListPartners,
	useReorderPartners,
} from "@/api/generated/partners/partners";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { pickVariant } from "@/lib/media";
import { move } from "@/lib/reorder";

/** "Mitra": the logo strip of the home page, as ordered cards. */
export function PartnersScreen() {
	const queryClient = useQueryClient();
	const partners = useListPartners();
	const reorder = useReorderPartners();
	const remove = useDeletePartner();
	const [target, setTarget] = useState<PartnerTarget | null>(null);
	const [doomed, setDoomed] = useState<Partner | null>(null);
	const refresh = () =>
		queryClient.invalidateQueries({ queryKey: getListPartnersQueryKey() });

	const head = {
		title: "Mitra",
		description:
			"Logo di jalur mitra beranda, dalam urutan yang Anda tentukan.",
	};
	if (partners.isError && !partners.data) {
		return (
			<AdminPage {...head}>
				<PageError>{failureMessage(partners.error)}</PageError>
			</AdminPage>
		);
	}
	if (!partners.data) {
		return (
			<AdminPage {...head}>
				<PageLoading />
			</AdminPage>
		);
	}
	const list = partners.data;

	async function moveTo(from: number, to: number) {
		const ids = move(
			list.map((partner) => partner.id),
			from,
			to,
		);
		try {
			await reorder.mutateAsync({ data: { ids } });
		} catch (error) {
			toast.error(failureMessage(error));
		}
		await refresh();
	}

	async function destroy(partner: Partner) {
		try {
			await remove.mutateAsync({ id: partner.id });
			toast.success("Mitra dihapus.");
		} catch (error) {
			toast.error(failureMessage(error));
		}
		setDoomed(null);
		await refresh();
	}

	return (
		<AdminPage
			{...head}
			actions={
				<Button type="button" onClick={() => setTarget("new")}>
					<PlusIcon data-icon="inline-start" />
					Tambah mitra
				</Button>
			}
		>
			{partners.isRefetchError ? (
				<RefreshFailed onRetry={() => void partners.refetch()} />
			) : null}

			{list.length === 0 ? <Empty>Belum ada mitra.</Empty> : null}
			<ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
				{list.map((partner, index) => {
					const logo = pickVariant(partner.logo.variants, 480);
					return (
						<li key={partner.id}>
							<Card size="sm" className="h-full">
								<CardContent className="grid gap-3">
									<div className="grid h-24 place-items-center rounded-lg bg-muted/40 p-2">
										{logo ? (
											<img
												src={logo.url}
												alt={`Logo ${partner.name}`}
												className="max-h-full max-w-full object-contain"
											/>
										) : null}
									</div>
									<div className="flex items-center gap-1">
										<span className="min-w-0 flex-1 truncate font-medium">
											{partner.name}
										</span>
										<OrderButtons
											index={index}
											count={list.length}
											label={partner.name}
											onMove={(to) => void moveTo(index, to)}
										/>
										<RowMenu label={`Menu ${partner.name}`}>
											<DropdownMenuItem onClick={() => setTarget(partner)}>
												Ubah
											</DropdownMenuItem>
											<DropdownMenuItem onClick={() => setDoomed(partner)}>
												Hapus
											</DropdownMenuItem>
										</RowMenu>
									</div>
								</CardContent>
							</Card>
						</li>
					);
				})}
			</ul>

			<PartnerDialog
				target={target}
				onClose={() => setTarget(null)}
				onSaved={refresh}
			/>
			<ConfirmDeleteDialog
				open={doomed !== null}
				title="Hapus mitra"
				description={`Hapus ${doomed?.name ?? "mitra ini"} dari jalur mitra? Mitra yang sudah dihapus tidak dapat dikembalikan.`}
				busy={remove.isPending}
				onConfirm={() => doomed && void destroy(doomed)}
				onClose={() => setDoomed(null)}
			/>
		</AdminPage>
	);
}
