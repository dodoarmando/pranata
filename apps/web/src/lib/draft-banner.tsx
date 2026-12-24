import { Button } from "@/components/ui/button";

function formatSavedAt(iso: string): string {
	return new Intl.DateTimeFormat("id-ID", {
		dateStyle: "medium",
		timeStyle: "short",
	}).format(new Date(iso));
}

// The banner every editor shows above its form when `useLocalDraft` found
// unsaved edits. `onRestore` applies them; "Buang" drops them.
export function DraftBanner({
	pending,
	onRestore,
	onDiscard,
}: Readonly<{
	pending: { savedAt: string } | null;
	onRestore: () => void;
	onDiscard: () => void;
}>) {
	if (!pending) return null;
	return (
		<div
			role="status"
			className="flex flex-col gap-3 rounded-lg border bg-muted/40 p-3 text-xs/relaxed sm:flex-row sm:items-center sm:justify-between"
		>
			<p>
				Ada perubahan yang belum tersimpan dari {formatSavedAt(pending.savedAt)}
				.
			</p>
			<div className="flex gap-2">
				<Button type="button" size="sm" onClick={onRestore}>
					Pulihkan
				</Button>
				<Button type="button" size="sm" variant="outline" onClick={onDiscard}>
					Buang
				</Button>
			</div>
		</div>
	);
}
