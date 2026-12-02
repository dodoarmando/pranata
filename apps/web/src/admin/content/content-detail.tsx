import type { UseQueryResult } from "@tanstack/react-query";
import type { ReactNode } from "react";
import type { ApiError } from "@/api/fetcher";
import { Skeleton } from "@/components/ui/skeleton";
import { messageFor } from "@/lib/errors";

// Query options for an editor's detail hook. The editor keeps its token and
// fields from the item it first got, so it must never open on a cached copy
// that a list action or another User has since changed.
export const FRESH_DETAIL = { query: { refetchOnMount: "always" } } as const;

// Renders `children` once the item was fetched after this screen opened;
// until then a skeleton, or the error. Every editor route uses it:
//   const post = useGetNewsPost(id, FRESH_DETAIL);
//   <ContentDetail query={post}>{(item) => <Form key={item.id} post={item} />}</ContentDetail>
export function ContentDetail<T>({
	query,
	children,
}: Readonly<{
	query: UseQueryResult<T, ApiError>;
	children: (item: T) => ReactNode;
}>) {
	if (query.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(query.error.messageCode)}
			</p>
		);
	}
	if (!query.data || !query.isFetchedAfterMount) {
		return (
			<div className="mx-auto flex max-w-5xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
		);
	}
	return children(query.data);
}
