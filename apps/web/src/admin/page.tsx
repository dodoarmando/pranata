import { type ComponentProps, type ReactNode, useId } from "react";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useUploading } from "@/lib/uploads";
import { cn } from "@/lib/utils";

// The frame of every admin screen: one heading, one width and one left edge,
// so nothing jumps between two items of the menu. The heading stands while
// the rest still loads.
export function AdminPage({
	title,
	description,
	actions,
	wide = false,
	children,
}: Readonly<{
	title: ReactNode;
	description?: ReactNode;
	// Buttons beside the heading, the main one last.
	actions?: ReactNode;
	// For a form as wide as the paper it is typed from: it takes the screen.
	wide?: boolean;
	children: ReactNode;
}>) {
	return (
		<div
			className={cn(
				"mx-auto flex w-full flex-1 flex-col gap-5",
				wide ? "max-w-[100rem]" : "max-w-6xl",
			)}
		>
			<div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
				<div className="grid min-w-0 gap-1">
					<h1 className="text-2xl font-semibold tracking-tight wrap-anywhere">
						{title}
					</h1>
					{description ? (
						<p className="max-w-prose text-sm/relaxed text-muted-foreground">
							{description}
						</p>
					) : null}
				</div>
				{actions ? (
					<div className="flex flex-wrap gap-2 empty:hidden">{actions}</div>
				) : null}
			</div>
			{children}
		</div>
	);
}

// The body of a screen whose data is on its way.
export function PageLoading() {
	return <Skeleton className="h-64 w-full" />;
}

// The body of a screen whose data did not come.
export function PageError({ children }: Readonly<{ children: ReactNode }>) {
	return (
		<p role="alert" className="text-sm/relaxed text-destructive">
			{children}
		</p>
	);
}

// One topic of a long form: what it is about on the left, its fields on the
// right. Lines part the topics; boxes are left to things that stand alone.
export function FormSection({
	title,
	description,
	actions,
	children,
}: Readonly<{
	title: ReactNode;
	description?: ReactNode;
	actions?: ReactNode;
	children: ReactNode;
}>) {
	const id = useId();
	return (
		<section
			aria-labelledby={id}
			className="grid gap-x-10 gap-y-4 border-t pt-5 lg:grid-cols-[17rem_minmax(0,1fr)]"
		>
			<div className="grid content-start gap-1">
				<h2 id={id} className="text-base font-semibold">
					{title}
				</h2>
				{description ? (
					<p className="max-w-prose text-sm/relaxed text-muted-foreground">
						{description}
					</p>
				) : null}
				{actions ? <div className="mt-2">{actions}</div> : null}
			</div>
			<div className="flex max-w-3xl min-w-0 flex-col gap-4">{children}</div>
		</section>
	);
}

// "Simpan". While a photo is still on its way it waits and says so: a form
// saved before its photo has arrived is stored without it.
export function SaveButton({
	pending,
	disabled,
	children = "Simpan",
	...props
}: Omit<ComponentProps<typeof Button>, "children"> &
	Readonly<{ pending: boolean; children?: string }>) {
	const uploading = useUploading();
	return (
		<Button
			type="submit"
			disabled={pending || uploading || disabled}
			{...props}
		>
			{pending ? "Menyimpan…" : uploading ? "Menunggu foto…" : children}
		</Button>
	);
}

// The buttons of a form. The bar stays at the bottom of the window, so saving
// is one tap away however long the form is.
export function FormBar({
	className,
	children,
	...props
}: ComponentProps<"div">) {
	return (
		<div
			className={cn(
				"sticky bottom-0 z-10 -mx-4 mt-auto -mb-4 flex flex-wrap items-center gap-2 border-t bg-background px-4 py-3 md:-mx-6 md:-mb-6 md:px-6",
				className,
			)}
			{...props}
		>
			{children}
		</div>
	);
}
