import { ArrowDown, ArrowUp } from "lucide-react";
import { Button } from "@/components/ui/button";

/** Naikkan/Turunkan buttons that reorder a list item without dragging (D-38). */
export function OrderButtons({
	index,
	count,
	label,
	disabled = false,
	onMove,
}: Readonly<{
	index: number;
	count: number;
	label: string;
	// While a change is on its way.
	disabled?: boolean;
	onMove: (to: number) => void;
}>) {
	return (
		<>
			<Button
				type="button"
				variant="ghost"
				size="icon"
				aria-label={`Naikkan ${label}`}
				disabled={disabled || index <= 0}
				onClick={() => onMove(index - 1)}
			>
				<ArrowUp aria-hidden="true" />
			</Button>
			<Button
				type="button"
				variant="ghost"
				size="icon"
				aria-label={`Turunkan ${label}`}
				disabled={disabled || index >= count - 1}
				onClick={() => onMove(index + 1)}
			>
				<ArrowDown aria-hidden="true" />
			</Button>
		</>
	);
}
