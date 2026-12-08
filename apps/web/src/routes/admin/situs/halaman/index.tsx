import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute, useRouteContext } from "@tanstack/react-router";
import { useState } from "react";
import { toast } from "sonner";
import {
	ContentListScreen,
	type ContentTab,
	statusColumn,
	titleColumn,
} from "@/admin/content/content-list";
import { useDocumentTitle } from "@/admin/document-title";
import { OrderButtons } from "@/admin/order-buttons";
import { errorCode } from "@/api/fetcher";
import { getListContentQueryKey } from "@/api/generated/content/content";
import type { PageMenu } from "@/api/generated/model";
import { useReorderPages } from "@/api/generated/pages/pages";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { PAGE_MENU_LABELS } from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";
import { can } from "@/lib/permissions";
import { move } from "@/lib/reorder";
import { tabSearch } from "@/lib/tab-search";

export const Route = createFileRoute("/admin/situs/halaman/")({
	validateSearch: tabSearch,
	component: PageList,
});

const ALL_MENUS = "all";
const MENU_ITEMS = [
	{ value: ALL_MENUS, label: "Semua menu" },
	...(Object.keys(PAGE_MENU_LABELS) as PageMenu[]).map((menu) => ({
		value: menu,
		label: PAGE_MENU_LABELS[menu],
	})),
];

// The counts by status cover every menu, so they would not describe the list
// once a menu is chosen.
const TABS: ContentTab[] = [
	{ value: "all", label: "Semua", params: {} },
	{ value: "draft", label: "Draf", params: { status: "draft" } },
	{ value: "submitted", label: "Diajukan", params: { status: "submitted" } },
	{ value: "published", label: "Terbit", params: { status: "published" } },
];

function PageList() {
	useDocumentTitle("Halaman");
	const { session } = useRouteContext({ from: "/admin" });
	const queryClient = useQueryClient();
	const reorder = useReorderPages();
	const [menu, setMenu] = useState<PageMenu | null>(null);
	const canOrder = can(session, "content.publish");

	async function reorderTo(ids: string[], parentMenu: PageMenu) {
		try {
			await reorder.mutateAsync({ data: { parent_menu: parentMenu, ids } });
		} catch (error) {
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		} finally {
			await queryClient.invalidateQueries({
				queryKey: getListContentQueryKey(),
			});
		}
	}

	return (
		<ContentListScreen
			kind="page"
			title="Halaman"
			description="Konten tanpa tanggal di bawah menu induk yang tetap."
			newLabel="Buat halaman"
			newTo="/admin/situs/halaman/baru"
			tabs={TABS}
			params={menu ? { menu } : {}}
			toolbar={
				<Select
					items={MENU_ITEMS}
					value={menu ?? ALL_MENUS}
					onValueChange={(value) =>
						setMenu(value === ALL_MENUS ? null : (value as PageMenu))
					}
				>
					<SelectTrigger aria-label="Menu induk" className="w-48">
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						{MENU_ITEMS.map((option) => (
							<SelectItem key={option.value} value={option.value}>
								{option.label}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
			}
			columns={[
				titleColumn((item) => (item.slug ? `/halaman/${item.slug}` : "")),
				{
					header: "Menu induk",
					cell: (item) =>
						item.parent_menu ? PAGE_MENU_LABELS[item.parent_menu] : "—",
				},
				statusColumn,
			]}
			rowTo={(id) => `/admin/situs/halaman/${id}`}
			rowEnd={(item, { index, items, complete }) =>
				menu && canOrder && complete ? (
					<OrderButtons
						index={index}
						count={items.length}
						label={item.title}
						onMove={(to) =>
							void reorderTo(
								move(
									items.map((other) => other.id),
									index,
									to,
								),
								menu,
							)
						}
					/>
				) : null
			}
		/>
	);
}
