import { Accordion as AccordionPrimitive } from "@base-ui/react/accordion";
import { ChevronDownIcon } from "lucide-react";
import { cn } from "@/lib/utils";

function Accordion({ className, ...props }: AccordionPrimitive.Root.Props) {
	return (
		<AccordionPrimitive.Root
			data-slot="accordion"
			className={cn("flex w-full flex-col", className)}
			{...props}
		/>
	);
}

function AccordionItem({ className, ...props }: AccordionPrimitive.Item.Props) {
	return (
		<AccordionPrimitive.Item
			data-slot="accordion-item"
			className={cn(className)}
			{...props}
		/>
	);
}

// The button that opens its panel, with a chevron that turns. `header` is the
// element around it: a heading by default, as the pattern asks; a menu whose
// groups are no headings passes a plain one.
function AccordionTrigger({
	className,
	children,
	header,
	...props
}: AccordionPrimitive.Trigger.Props &
	Readonly<{ header?: AccordionPrimitive.Header.Props["render"] }>) {
	return (
		<AccordionPrimitive.Header render={header} className="flex">
			<AccordionPrimitive.Trigger
				data-slot="accordion-trigger"
				className={cn(
					"group/accordion-trigger flex flex-1 items-center gap-2 rounded-md text-left text-sm font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring/50 [&_svg]:size-4 [&_svg]:shrink-0",
					className,
				)}
				{...props}
			>
				{children}
				<ChevronDownIcon
					aria-hidden="true"
					className="ml-auto opacity-70 transition-transform duration-200 group-data-panel-open/accordion-trigger:rotate-180 motion-reduce:transition-none"
				/>
			</AccordionPrimitive.Trigger>
		</AccordionPrimitive.Header>
	);
}

function AccordionContent({
	className,
	children,
	...props
}: AccordionPrimitive.Panel.Props) {
	return (
		<AccordionPrimitive.Panel
			data-slot="accordion-content"
			className="h-(--accordion-panel-height) overflow-hidden transition-[height] duration-200 ease-out data-ending-style:h-0 data-starting-style:h-0 motion-reduce:transition-none"
			{...props}
		>
			<div className={cn(className)}>{children}</div>
		</AccordionPrimitive.Panel>
	);
}

export { Accordion, AccordionContent, AccordionItem, AccordionTrigger };
