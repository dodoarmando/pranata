import type { ContentStatus } from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { STATUS_LABELS } from "@/lib/content-labels";

// Submitted waits for someone, so it stands out in the warning's amber; Published
// is the usual state, in a quiet tint of the Village's colour.
const VARIANTS = {
	draft: "outline",
	submitted: "warning",
	published: "positive",
} as const satisfies Record<ContentStatus, string>;

export function StatusBadge({ status }: Readonly<{ status: ContentStatus }>) {
	return <Badge variant={VARIANTS[status]}>{STATUS_LABELS[status]}</Badge>;
}
