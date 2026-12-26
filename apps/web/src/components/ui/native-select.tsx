import { ChevronDownIcon } from "lucide-react";
import type * as React from "react";
import { cn } from "@/lib/utils";

// The browser's own list, for forms typed with the keyboard: it takes letters
// while it is closed, from the first one after Tab. `Select` mounts its items
// only once it has the focus and loses the letters typed until then.
function NativeSelect({
	className,
	children,
	...props
}: React.ComponentProps<"select">) {
	return (
		<div data-slot="native-select" className="relative w-full min-w-0">
			<select
				className={cn(
					"h-9 w-full min-w-0 appearance-none truncate rounded-md text-base focus-visible:ring-3 aria-invalid:ring-1 md:text-sm border border-input bg-background py-1 pr-7 pl-2.5 transition-colors outline-none focus-visible:border-ring focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-destructive/20 dark:bg-input/30 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40",
					className,
				)}
				{...props}
			>
				{children}
			</select>
			<ChevronDownIcon
				aria-hidden="true"
				className="pointer-events-none absolute top-1/2 right-2 size-4 -translate-y-1/2 text-muted-foreground"
			/>
		</div>
	);
}

export { NativeSelect };
