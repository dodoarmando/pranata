import { useQueryClient } from "@tanstack/react-query";
import { PlusIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { ConfirmDeleteDialog } from "@/admin/apbdes/shared";
import { Empty, RefreshFailed, RowMenu } from "@/admin/government/shared";
import {
	QuickLinkDialog,
	type QuickLinkTarget,
} from "@/admin/home-lists/quick-link-dialog";
import { failureMessage } from "@/admin/home-lists/shared";
import { OrderButtons } from "@/admin/order-buttons";
import type { QuickLink } from "@/api/generated/model";
import {
	getListQuickLinksQueryKey,
	useDeleteQuickLink,
	useListQuickLinks,
	useReorderQuickLinks,
} from "@/api/generated/quick-links/quick-links";
import { Button } from "@/components/ui/button";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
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

	if (links.isError && !links.data) {
		return (
			<p role="alert" className="text-destructive">
				{failureMessage(links.error)}
			</p>
		);
	}
	if (!links.data) {
		return (
			<div className="mx-auto flex max-w-5xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-64 w-full" />
			</div>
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
		<div className="mx-auto flex max-w-5xl flex-col gap-4">
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div className="grid gap-1">
					<h2 className="text-2xl font-semibold">Tautan cepat</h2>
					<p className="text-xs/relaxed text-muted-foreground">
						Pintasan di bawah kotak pencarian beranda, paling banyak 6.
					</p>
				</div>
				<Button
					type="button"
					disabled={list.length >= QUICK_LINKS_MAX}
					onClick={() => setTarget("new")}
				>
					<PlusIcon data-icon="inline-start" />
					Tambah tautan
				</Button>
			</div>

			{links.isRefetchError ? (
				<RefreshFailed onRetry={() => void links.refetch()} />
			) : null}

			{list.length === 0 ? (
				<Empty>Belum ada tautan cepat.</Empty>
			) : (
				<Table>
					<TableHeader>
						<TableRow>
							<TableHead>Teks</TableHead>
							<TableHead>Tujuan</TableHead>
							<TableHead>Urutan</TableHead>
							<TableHead>
								<span className="sr-only">Aksi</span>
							</TableHead>
						</TableRow>
					</TableHeader>
					<TableBody>
						{list.map((link, index) => (
							<TableRow key={link.id}>
								<TableCell className="font-medium">{link.label}</TableCell>
								<TableCell className="break-all">{link.target}</TableCell>
								<TableCell>
									<OrderButtons
										index={index}
										count={list.length}
										label={link.label}
										onMove={(to) => void moveTo(index, to)}
									/>
								</TableCell>
								<TableCell className="text-right">
									<RowMenu label={`Menu ${link.label}`}>
										<DropdownMenuItem onClick={() => setTarget(link)}>
											Ubah
										</DropdownMenuItem>
										<DropdownMenuItem onClick={() => setDoomed(link)}>
											Hapus
										</DropdownMenuItem>
									</RowMenu>
								</TableCell>
							</TableRow>
						))}
					</TableBody>
				</Table>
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
		</div>
	);
}
