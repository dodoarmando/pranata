import { type ComponentProps, type ReactNode, useEffect, useRef } from "react";

// Lean form controls for the public site (D-08, D-38, ADR 0008): native
// elements with no Base UI, cva or tailwind-merge, so a public page's first
// load stays small. Admin screens keep the richer components beside this file.

function join(...parts: (string | false | null | undefined)[]): string {
	return parts.filter(Boolean).join(" ");
}

const FOCUS =
	"outline-none focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:ring-offset-1";

const BUTTON_BASE = `inline-flex shrink-0 items-center justify-center gap-2 rounded-lg font-medium whitespace-nowrap transition-colors disabled:pointer-events-none disabled:opacity-50 [&_svg]:size-5 [&_svg]:shrink-0 ${FOCUS}`;

const BUTTON_VARIANTS = {
	primary:
		"min-h-11 px-4 bg-primary text-primary-foreground hover:bg-[color-mix(in_oklch,var(--primary),black_15%)]",
	outline:
		"min-h-11 px-4 border border-border bg-background text-foreground hover:bg-muted",
	ghost: "min-h-11 px-4 text-foreground hover:bg-muted",
	icon: "size-11 text-foreground hover:bg-muted",
} as const;

export type SiteButtonVariant = keyof typeof BUTTON_VARIANTS;

export function SiteButton({
	variant = "primary",
	type = "button",
	className,
	...props
}: ComponentProps<"button"> & { variant?: SiteButtonVariant }) {
	return (
		<button
			type={type}
			className={join(BUTTON_BASE, BUTTON_VARIANTS[variant], className)}
			{...props}
		/>
	);
}

export function SiteInput({ className, ...props }: ComponentProps<"input">) {
	return (
		<input
			className={join(
				"min-h-11 w-full min-w-0 rounded-lg border border-input bg-background px-3 text-base text-foreground placeholder:text-muted-foreground",
				FOCUS,
				className,
			)}
			{...props}
		/>
	);
}

type SiteDialogProps = {
	open: boolean;
	onClose: () => void;
	// The dialog's accessible name.
	label: string;
	className?: string;
	children: ReactNode;
};

// A modal native <dialog>. The parent owns `open`; Escape and a click on the
// backdrop ask it to close through `onClose`. Focus goes back to the element
// that opened it.
export function SiteDialog({
	open,
	onClose,
	label,
	className,
	children,
}: SiteDialogProps) {
	const ref = useRef<HTMLDialogElement>(null);
	const opener = useRef<HTMLElement | null>(null);
	const wantsOpen = useRef(open);
	wantsOpen.current = open;

	useEffect(() => {
		const dialog = ref.current;
		if (!dialog) return;
		if (open && !dialog.open) {
			opener.current =
				document.activeElement instanceof HTMLElement
					? document.activeElement
					: null;
			dialog.showModal();
		} else if (!open && dialog.open) {
			dialog.close();
		}
	}, [open]);

	return (
		// biome-ignore lint/a11y/useKeyWithClickEvents: the backdrop click has a keyboard twin, Escape (the cancel event).
		<dialog
			ref={ref}
			aria-label={label}
			className={join(
				"m-auto max-h-[calc(100dvh-2rem)] w-[min(100%-2rem,32rem)] overflow-auto rounded-xl bg-background p-0 text-foreground backdrop:bg-black/50",
				className,
			)}
			onClose={() => {
				// Fires for every close, including one the browser forces on a
				// repeated Escape; tell the parent if it still thinks it is open.
				opener.current?.focus();
				opener.current = null;
				if (wantsOpen.current) onClose();
			}}
			onCancel={(event) => {
				// Escape: keep the element open until the parent says so.
				event.preventDefault();
				onClose();
			}}
			onClick={(event) => {
				// A click on the backdrop lands on the dialog itself, outside its box.
				if (event.target !== event.currentTarget) return;
				const box = event.currentTarget.getBoundingClientRect();
				const inside =
					event.clientX >= box.left &&
					event.clientX <= box.right &&
					event.clientY >= box.top &&
					event.clientY <= box.bottom;
				if (!inside) onClose();
			}}
		>
			{children}
		</dialog>
	);
}
