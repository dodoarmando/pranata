import { Button } from "@/components/ui/button";

/** Leads through the pages of a long list; nothing for one of a single page. */
export function Pager({
	total,
	pageSize,
	page,
	onPage,
}: Readonly<{
	total: number;
	pageSize: number;
	page: number;
	onPage: (page: number) => void;
}>) {
	const pages = Math.ceil(total / pageSize);
	if (pages <= 1) return null;
	return (
		<div className="flex items-center gap-2 text-sm/relaxed text-muted-foreground">
			<Button
				type="button"
				variant="outline"
				size="sm"
				disabled={page <= 1}
				onClick={() => onPage(page - 1)}
			>
				Sebelumnya
			</Button>
			<span>
				Halaman {page} dari {pages}
			</span>
			<Button
				type="button"
				variant="outline"
				size="sm"
				disabled={page >= pages}
				onClick={() => onPage(page + 1)}
			>
				Berikutnya
			</Button>
		</div>
	);
}
