import type { UseQueryResult } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { AdminPage, PageError, PageLoading } from "@/admin/page";
import type { ApiError } from "@/api/fetcher";
import { messageFor } from "@/lib/errors";

// Query options for an editor's detail hook. The editor keeps its token and
// fields from the item it first got, so it must never open on a cached copy
// that a list action or another User has since changed.
export const FRESH_DETAIL = { query: { refetchOnMount: "always" } } as const;

// Renders `children` once the item was fetched after this screen opened;
// until then a skeleton, or the error. Every editor route uses it:
//   const post = useGetNewsPost(id, FRESH_DETAIL);
//   <ContentDetail title="Ubah berita" query={post}>{(item) => <Form key={item.id} post={item} />}</ContentDetail>
export function ContentDetail<T>({
	title,
	query,
	children,
}: Readonly<{
	// The editor's heading, shown while the item loads; none in a dialog, which
	// has its own.
	title?: string;
	query: UseQueryResult<T, ApiError>;
	children: (item: T) => ReactNode;
}>) {
	if (!query.isError && query.data && query.isFetchedAfterMount) {
		return children(query.data);
	}
	const body = query.isError ? (
		<PageError>{messageFor(query.error.messageCode)}</PageError>
	) : (
		<PageLoading />
	);
	return title ? <AdminPage title={title}>{body}</AdminPage> : body;
}
