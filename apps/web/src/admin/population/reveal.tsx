import { useMutation } from "@tanstack/react-query";
import { useRouteContext } from "@tanstack/react-router";
import { EyeIcon, EyeOffIcon } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
import { actionMessage } from "@/admin/government/error-message";
import { Button } from "@/components/ui/button";
import { can } from "@/lib/permissions";

/**
 * Asks for the full numbers of a page once somebody presses the button. Each
 * time leaves an Audit Entry (D-68), so the answer holds for as long as the
 * page is open and `version` names the same data: hiding the numbers, showing
 * them again or a refetch asks for nothing. They live in this component alone,
 * never in the cache.
 */
export function useReveal<Numbers>({
	version,
	ask,
	hasNumbers,
}: Readonly<{
	version: string;
	ask: () => Promise<Numbers>;
	// Whether there is anything to show.
	hasNumbers: boolean;
}>): { numbers: Numbers | null; button: ReactNode } {
	const { session } = useRouteContext({ from: "/admin" });
	const [hidden, setHidden] = useState(false);
	// A second press can come before the button is drawn as pressed.
	const asking = useRef(false);
	const reveal = useMutation({
		mutationFn: (_version: string) => ask(),
		// Offline it fails at once, instead of waiting without a word.
		networkMode: "always",
		gcTime: 0,
		onSettled: () => {
			asking.current = false;
		},
	});
	const answer = reveal.variables === version ? (reveal.data ?? null) : null;
	const shown = answer !== null && !hidden;

	function press() {
		if (answer) {
			setHidden(!hidden);
			return;
		}
		if (asking.current) return;
		asking.current = true;
		setHidden(false);
		reveal.mutate(version);
	}

	if (!hasNumbers || !can(session, "resident.sensitive")) {
		return { numbers: null, button: null };
	}
	return {
		numbers: shown ? answer : null,
		button: (
			<div className="grid justify-items-start gap-2">
				<Button
					type="button"
					variant="outline"
					size="sm"
					disabled={reveal.isPending}
					onClick={press}
				>
					{shown ? (
						<EyeOffIcon data-icon="inline-start" />
					) : (
						<EyeIcon data-icon="inline-start" />
					)}
					{shown ? "Sembunyikan nomor" : "Tampilkan nomor"}
				</Button>
				{reveal.isError ? (
					<p role="alert" className="text-sm/relaxed text-destructive">
						{actionMessage(reveal.error)}
					</p>
				) : null}
			</div>
		),
	};
}

/** A NIK or family card number, masked until it is revealed. */
export function NumberText({
	full,
	masked,
}: Readonly<{ full?: string | null; masked?: string | null }>) {
	return <span className="tabular-nums">{full ?? masked}</span>;
}
