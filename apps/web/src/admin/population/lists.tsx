import type { ReactNode } from "react";
import { actionMessage } from "@/admin/government/error-message";
import { PageLoading } from "@/admin/page";
import type { PopulationLists } from "@/api/generated/model";
import { useGetPopulationLists } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";

// The family card's lists never change while Pranata runs.
function useListsQuery() {
	return useGetPopulationLists({
		query: { staleTime: Number.POSITIVE_INFINITY },
	});
}

/** The lists once they are there, for what can do without them until then. */
export function useLists(): PopulationLists | undefined {
	return useListsQuery().data;
}

/**
 * Shows what needs the words of the lists once they are there. Without them a
 * recorded value would look like one that is not filled in.
 */
export function WithLists({
	children,
}: Readonly<{ children: (lists: PopulationLists) => ReactNode }>) {
	const lists = useListsQuery();
	if (lists.data) return children(lists.data);
	if (!lists.isError || lists.isFetching) return <PageLoading />;
	return (
		<div
			role="alert"
			className="flex flex-wrap items-center gap-3 text-sm/relaxed"
		>
			<span className="text-destructive">
				Daftar isian gagal dimuat. {actionMessage(lists.error)}
			</span>
			<Button
				type="button"
				variant="outline"
				size="sm"
				onClick={() => void lists.refetch()}
			>
				Coba lagi
			</Button>
		</div>
	);
}
