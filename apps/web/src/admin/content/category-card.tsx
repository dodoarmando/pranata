import { useCallback } from "react";
import {
	CategoryListDialog,
	NEWS_CATEGORY_HOOKS,
} from "@/admin/content/category-list-dialog";
import { useListCategories } from "@/api/generated/categories/categories";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";

// The Categories News Posts and Events share (D-28), and the one in use. The
// built-in "Umum" stands in until a category is picked, and for one that was
// deleted meanwhile; `idToSend` is what a save puts in `category_id` (null
// leaves the choice to the API's built-in).
export function useCategoryChoice(categoryId: string | null) {
	const list = useListCategories().data ?? [];
	const selected =
		list.find((category) => category.id === categoryId) ??
		list.find((category) => category.is_builtin);
	const idToSend = useCallback(
		(id: string | null) => (id && selected ? selected.id : null),
		[selected],
	);
	return { list, selected, idToSend };
}

// The picker of the editor's category, with "Kelola kategori" for those who
// may publish. `label` names the card and the picker.
export function CategoryCard({
	label,
	choice,
	onChange,
	readOnly,
	canPublish,
	error,
}: Readonly<{
	label: string;
	choice: ReturnType<typeof useCategoryChoice>;
	onChange: (id: string) => void;
	readOnly: boolean;
	canPublish: boolean;
	error: string | undefined;
}>) {
	const { list, selected } = choice;
	return (
		<Card>
			<CardHeader>
				<CardTitle>{label}</CardTitle>
			</CardHeader>
			<CardContent className="flex flex-col gap-2">
				<Select
					items={list.map((category) => ({
						value: category.id,
						label: category.name,
					}))}
					value={selected?.id ?? null}
					disabled={readOnly}
					onValueChange={(value) => value && onChange(value)}
				>
					<SelectTrigger aria-label={label} className="w-full">
						<SelectValue placeholder="Pilih kategori" />
					</SelectTrigger>
					<SelectContent>
						{list.map((category) => (
							<SelectItem key={category.id} value={category.id}>
								{category.name}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
				{error ? (
					<p role="alert" className="text-xs/relaxed text-destructive">
						{error}
					</p>
				) : null}
				{canPublish ? (
					<div className="-ml-2.5">
						<CategoryListDialog
							title="Kelola kategori"
							hooks={NEWS_CATEGORY_HOOKS}
						/>
					</div>
				) : null}
			</CardContent>
		</Card>
	);
}
