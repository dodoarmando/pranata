import { useQueryClient } from "@tanstack/react-query";
import { PlusIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { ConfirmDeleteDialog } from "@/admin/apbdes/shared";
import { DataTable } from "@/admin/data-table";
import { Empty, RefreshFailed, RowMenu } from "@/admin/government/shared";
import {
	QuickLinkDialog,
	type QuickLinkTarget,
} from "@/admin/home-lists/quick-link-dialog";
import { failureMessage } from "@/admin/home-lists/shared";
import { OrderButtons } from "@/admin/order-buttons";
import { AdminPage, PageError, PageLoading } from "@/admin/page";
import type { QuickLink } from "@/api/generated/model";
import {
	getListQuickLinksQueryKey,
	useDeleteQuickLink,
	useListQuickLinks,
	useReorderQuickLinks,
} from "@/api/generated/quick-links/quick-links";
import { Button } from "@/components/ui/button";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { move } from "@/lib/reorder";

// At most this many fit under the search box (the API refuses more).
const QUICK_LINKS_MAX = 6;

/** "Tautan cepat": the shortcuts under the home page search box, as a table. */
export function QuickLinksScreen() {
	const queryClient = useQueryClient();
	const links = useListQuickLinks();
	const reorder = useReorderQuickLinks();
	const remove = useDeleteQuickLink();
	const [target, setTarget] = useState<QuickLinkTarget | null>(null);
	const [doomed, setDoomed] = useState<QuickLink | null>(null);
	const refresh = () =>
		queryClient.invalidateQueries({ queryKey: getListQuickLinksQueryKey() });

	const head = {
		title: "Tautan cepat",
		description: "Pintasan di bawah kotak pencarian beranda, paling banyak 6.",
	};
	if (links.isError && !links.data) {
		return (
			<AdminPage {...head}>
				<PageError>{failureMessage(links.error)}</PageError>
			</AdminPage>
		);
	}
	if (!links.data) {
		return (
			<AdminPage {...head}>
				<PageLoading />
			</AdminPage>
		);
	}
	const list = links.data;

	async function moveTo(from: number, to: number) {
		const ids = move(
			list.map((link) => link.id),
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

	async function destroy(link: QuickLink) {
		try {
			await remove.mutateAsync({ id: link.id });
			toast.success("Tautan dihapus.");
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
				<Button
					type="button"
					disabled={list.length >= QUICK_LINKS_MAX}
					onClick={() => setTarget("new")}
				>
					<PlusIcon data-icon="inline-start" />
					Tambah tautan
				</Button>
			}
		>
			{links.isRefetchError ? (
				<RefreshFailed onRetry={() => void links.refetch()} />
			) : null}

			{list.length === 0 ? (
				<Empty>Belum ada tautan cepat.</Empty>
			) : (
				<DataTable
					rows={list}
					rowKey={(link) => link.id}
					columns={[
						{
							header: "Teks",
							cell: (link) => <span className="font-medium">{link.label}</span>,
						},
						{
							header: "Tujuan",
							cell: (link) => <span className="break-all">{link.target}</span>,
						},
						{
							header: "Urutan",
							control: true,
							cell: (link, index) => (
								<OrderButtons
									index={index}
									count={list.length}
									label={link.label}
									onMove={(to) => void moveTo(index, to)}
								/>
							),
						},
					]}
					menu={(link) => (
						<RowMenu label={`Menu ${link.label}`}>
							<DropdownMenuItem onClick={() => setTarget(link)}>
								Ubah
							</DropdownMenuItem>
							<DropdownMenuItem onClick={() => setDoomed(link)}>
								Hapus
							</DropdownMenuItem>
						</RowMenu>
					)}
				/>
			)}

			<QuickLinkDialog
				target={target}
				onClose={() => setTarget(null)}
				onSaved={refresh}
			/>
			<ConfirmDeleteDialog
				open={doomed !== null}
				title="Hapus tautan cepat"
				description={`Hapus tautan ${doomed?.label ?? "ini"} dari beranda? Tautan yang sudah dihapus tidak dapat dikembalikan.`}
				busy={remove.isPending}
				onConfirm={() => doomed && void destroy(doomed)}
				onClose={() => setDoomed(null)}
			/>
		</AdminPage>
	);
}
