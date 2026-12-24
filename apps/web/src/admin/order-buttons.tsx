import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp } from "lucide-react";
import { Button } from "@/components/ui/button";

/** Naikkan/Turunkan buttons that reorder a list item without dragging (D-38). */
export function OrderButtons({
	index,
	count,
	label,
	disabled = false,
	sideways = false,
	onMove,
}: Readonly<{
	index: number;
	count: number;
	label: string;
	// While a change is on its way.
	disabled?: boolean;
	// For items that stand beside each other instead of under each other.
	sideways?: boolean;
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
				{sideways ? (
					<ArrowLeft aria-hidden="true" />
				) : (
					<ArrowUp aria-hidden="true" />
				)}
			</Button>
			<Button
				type="button"
				variant="ghost"
				size="icon"
				aria-label={`Turunkan ${label}`}
				disabled={disabled || index >= count - 1}
				onClick={() => onMove(index + 1)}
			>
				{sideways ? (
					<ArrowRight aria-hidden="true" />
				) : (
					<ArrowDown aria-hidden="true" />
				)}
			</Button>
		</>
	);
}
