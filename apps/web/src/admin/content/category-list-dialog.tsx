import {
	type UseMutationResult,
	type UseQueryResult,
	useQueryClient,
} from "@tanstack/react-query";
import {
	CheckIcon,
	PencilIcon,
	PlusIcon,
	Trash2Icon,
	XIcon,
} from "lucide-react";
import { type FormEvent, useState } from "react";
import { toast } from "sonner";
import { OrderButtons } from "@/admin/order-buttons";
import { type ApiError, errorCode } from "@/api/fetcher";
import {
	getListCategoriesQueryKey,
	getListContactCategoriesQueryKey,
	useCreateCategory,
	useCreateContactCategory,
	useDeleteCategory,
	useDeleteContactCategory,
	useListCategories,
	useListContactCategories,
	useReorderCategories,
	useReorderContactCategories,
	useUpdateCategory,
	useUpdateContactCategory,
} from "@/api/generated/categories/categories";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
	DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { messageFor } from "@/lib/errors";
import { move } from "@/lib/reorder";

const NAME_MAX = 40;

export interface CategoryItem {
	id: string;
	name: string;
	// Only News Categories have a built-in one ("Umum"): it cannot be deleted.
	is_builtin?: boolean;
}

// The five generated hooks of one kind of category, so the same dialog serves
// News Categories and Contact Categories.
export interface CategoryHooks {
	queryKey: readonly unknown[];
	useList: () => UseQueryResult<CategoryItem[], ApiError>;
	useCreate: () => UseMutationResult<
		unknown,
		ApiError,
		{ data: { name: string } }
	>;
	useUpdate: () => UseMutationResult<
		unknown,
		ApiError,
		{ id: string; data: { name: string } }
	>;
	useDelete: () => UseMutationResult<unknown, ApiError, { id: string }>;
	useReorder: () => UseMutationResult<
		unknown,
		ApiError,
		{ data: { ids: string[] } }
	>;
}

export const NEWS_CATEGORY_HOOKS: CategoryHooks = {
	queryKey: getListCategoriesQueryKey(),
	useList: useListCategories,
	useCreate: useCreateCategory,
	useUpdate: useUpdateCategory,
	useDelete: useDeleteCategory,
	useReorder: useReorderCategories,
};

export const CONTACT_CATEGORY_HOOKS: CategoryHooks = {
	queryKey: getListContactCategoriesQueryKey(),
	useList: useListContactCategories,
	useCreate: useCreateContactCategory,
	useUpdate: useUpdateContactCategory,
	useDelete: useDeleteContactCategory,
	useReorder: useReorderContactCategories,
};

// A button that opens the list of categories, to rename, delete, reorder and
// add (needs `content.publish`, which the caller checks before showing it).
export function CategoryListDialog({
	title,
	hooks,
	label = "Kelola kategori",
}: Readonly<{
	title: string;
	hooks: CategoryHooks;
	// The button's text.
	label?: string;
}>) {
	const queryClient = useQueryClient();
	const list = hooks.useList();
	const create = hooks.useCreate();
	const update = hooks.useUpdate();
	const remove = hooks.useDelete();
	const reorder = hooks.useReorder();
	const [adding, setAdding] = useState("");
	const [editing, setEditing] = useState<{ id: string; name: string } | null>(
		null,
	);
	const busy =
		create.isPending ||
		update.isPending ||
		remove.isPending ||
		reorder.isPending;
	const items = list.data ?? [];

	// Runs a write, then refreshes the list whatever happened: a refused one
	// leaves nothing stale, and the editor's picker reads the same query.
	async function run(write: () => Promise<unknown>): Promise<boolean> {
		try {
			await write();
			return true;
		} catch (error) {
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
			return false;
		} finally {
			await queryClient.invalidateQueries({ queryKey: hooks.queryKey });
		}
	}

	async function add(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		event.stopPropagation();
		const name = adding.trim();
		if (name === "") return;
		if (await run(() => create.mutateAsync({ data: { name } }))) setAdding("");
	}

	async function rename(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		event.stopPropagation();
		if (!editing || editing.name.trim() === "") return;
		const target = editing;
		const saved = await run(() =>
			update.mutateAsync({ id: target.id, data: { name: target.name.trim() } }),
		);
		if (saved) setEditing(null);
	}

	return (
		<Dialog>
			<DialogTrigger
				render={<Button type="button" variant="ghost" size="sm" />}
			>
				{label}
			</DialogTrigger>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>{title}</DialogTitle>
					<DialogDescription>
						Urutan di sini menjadi urutan pilihan kategori.
					</DialogDescription>
				</DialogHeader>

				{list.isError && !list.data ? (
					<p role="alert" className="text-sm/relaxed text-destructive">
						{messageFor(list.error.messageCode)}
					</p>
				) : null}
				<ul className="flex flex-col gap-1">
					{items.map((item, index) => (
						<li key={item.id} className="flex items-center gap-1">
							{editing?.id === item.id ? (
								<form
									onSubmit={rename}
									className="flex flex-1 items-center gap-1"
								>
									<Input
										aria-label={`Nama baru untuk ${item.name}`}
										maxLength={NAME_MAX}
										autoComplete="off"
										autoFocus
										value={editing.name}
										onChange={(event) =>
											setEditing({ id: item.id, name: event.target.value })
										}
									/>
									<Button
										type="submit"
										variant="ghost"
										size="icon"
										aria-label="Simpan nama"
										disabled={busy}
									>
										<CheckIcon aria-hidden="true" />
									</Button>
									<Button
										type="button"
										variant="ghost"
										size="icon"
										aria-label="Batal ubah nama"
										onClick={() => setEditing(null)}
									>
										<XIcon aria-hidden="true" />
									</Button>
								</form>
							) : (
								<>
									<span className="min-w-0 flex-1 truncate px-2 text-sm/relaxed">
										{item.name}
									</span>
									<OrderButtons
										index={index}
										count={items.length}
										label={item.name}
										onMove={(to) =>
											void run(() =>
												reorder.mutateAsync({
													data: {
														ids: move(
															items.map((other) => other.id),
															index,
															to,
														),
													},
												}),
											)
										}
									/>
									<Button
										type="button"
										variant="ghost"
										size="icon"
										aria-label={`Ubah nama ${item.name}`}
										disabled={busy}
										onClick={() => setEditing({ id: item.id, name: item.name })}
									>
										<PencilIcon aria-hidden="true" />
									</Button>
									{item.is_builtin ? null : (
										<Button
											type="button"
											variant="ghost"
											size="icon"
											aria-label={`Hapus ${item.name}`}
											disabled={busy}
											onClick={() =>
												void run(() => remove.mutateAsync({ id: item.id }))
											}
										>
											<Trash2Icon aria-hidden="true" />
										</Button>
									)}
								</>
							)}
						</li>
					))}
				</ul>

				<form onSubmit={add} className="flex items-center gap-2">
					<Input
						aria-label="Nama kategori baru"
						placeholder="Nama kategori baru"
						maxLength={NAME_MAX}
						autoComplete="off"
						value={adding}
						onChange={(event) => setAdding(event.target.value)}
					/>
					<Button type="submit" disabled={busy || adding.trim() === ""}>
						<PlusIcon data-icon="inline-start" />
						Tambah kategori
					</Button>
				</form>
				<DialogFooter showCloseButton />
			</DialogContent>
		</Dialog>
	);
}
