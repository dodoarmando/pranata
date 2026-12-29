import type { UseQueryResult } from "@tanstack/react-query";
import { type ReactNode, useEffect } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { Empty, RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { Pager } from "@/admin/pager";
import {
	filterCount,
	type SearchStore,
	useSearch,
} from "@/admin/population/search-store";
import { formatCount } from "@/lib/format-count";
import { cn } from "@/lib/utils";

// The API's.
const PAGE_SIZE = 50;

/** Why digits find nothing, or `null` when that is not the reason. */
function digitsProblem(text: string, byName: boolean): string | null {
	const digits = text.replace(/[\s.-]/g, "");
	if (!/^\d+$/.test(digits)) return null;
	if (byName) return "Dicari menurut nama saja, bukan menurut nomor.";
	return digits.length === 16
		? null
		: "NIK dan nomor KK dicari lengkap, 16 angka.";
}

/** What a search found: how many, the page of them, and the way on. */
export function Results<Filter, Page extends { total: number }>({
	store,
	query,
	noun,
	nothingYet,
	byName = false,
	children,
}: Readonly<{
	store: SearchStore<Filter>;
	query: UseQueryResult<Page>;
	// "orang"
	noun: string;
	// For a Village where none is recorded.
	nothingYet: string;
	// No number is looked for.
	byName?: boolean;
	children: (page: Page) => ReactNode;
}>) {
	const { asked } = useSearch(store);
	const { data, isPlaceholderData: isOld } = query;
	const pages = data && !isOld ? Math.ceil(data.total / PAGE_SIZE) : null;

	// The last page can be gone, once people on it are.
	useEffect(() => {
		if (pages && asked.page > pages) store.goTo(pages);
	}, [pages, asked.page, store]);

	if (query.isError && !(data && !isOld)) {
		return <PageError>{errorMessage(query.error)}</PageError>;
	}
	if (!data) return <PageLoading />;
	const { text = "" } = asked.filter;
	return (
		<div className="flex flex-col gap-3" aria-busy={isOld}>
			{query.isRefetchError ? (
				<RefreshFailed onRetry={() => void query.refetch()} />
			) : null}
			<p role="status" className="text-sm/relaxed text-muted-foreground">
				{formatCount(data.total)} {noun}
			</p>
			{data.total > 0 ? (
				<div className={cn(isOld && "opacity-60")}>{children(data)}</div>
			) : (
				<Empty>
					{digitsProblem(text, byName) ??
						(filterCount(asked.filter) > 0
							? "Tidak ada yang cocok."
							: nothingYet)}
				</Empty>
			)}
			<Pager
				total={data.total}
				pageSize={PAGE_SIZE}
				page={asked.page}
				onPage={(page) => {
					store.goTo(page);
					window.scrollTo({ top: 0 });
				}}
			/>
		</div>
	);
}
