import type { ContentStatus } from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { STATUS_LABELS } from "@/lib/content-labels";

const VARIANTS = {
	draft: "secondary",
	submitted: "outline",
	published: "default",
} as const satisfies Record<ContentStatus, string>;

export function StatusBadge({ status }: Readonly<{ status: ContentStatus }>) {
	return <Badge variant={VARIANTS[status]}>{STATUS_LABELS[status]}</Badge>;
}
