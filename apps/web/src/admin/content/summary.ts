import type {
	CategoryRef,
	ContentAuthor,
	ContentKind,
	ContentStatus,
	ContentSummary,
} from "@/api/generated/model";

// What every workflow item of the editor shows, whatever its kind.
interface WorkflowItem {
	id: string;
	status: ContentStatus;
	title: string;
	slug?: string | null;
	author: ContentAuthor;
	can_edit: boolean;
	category?: CategoryRef | null;
	// Events only.
	cancelled?: boolean;
	first_published_at?: string | null;
	updated_at: string;
}

// The item as the publication bar sees it. `token` is the `updated_at` the
// editor will send next, which may differ from the item's (a restored draft).
export function summaryOf(
	kind: ContentKind,
	item: WorkflowItem,
	token: string,
): ContentSummary {
	return {
		id: item.id,
		kind,
		status: item.status,
		title: item.title,
		slug: item.slug ?? null,
		author: item.author,
		can_edit: item.can_edit,
		cancelled: item.cancelled ?? false,
		category: item.category ?? null,
		first_published_at: item.first_published_at ?? null,
		updated_at: token,
	};
}

// A move between statuses or a new address answers with the summary; this
// puts what that changes back into the editor's item.
export function withSummary<T extends WorkflowItem>(
	item: T,
	summary: ContentSummary,
): T {
	return {
		...item,
		status: summary.status,
		slug: summary.slug ?? null,
		first_published_at: summary.first_published_at ?? null,
		can_edit: summary.can_edit,
		updated_at: summary.updated_at,
	};
}
