import { Link, type LinkProps } from "@tanstack/react-router";
import { ChevronDownIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { EventSearch } from "@/admin/population/event-search";
import { useCanRecord } from "@/admin/population/use-can-change";
import { Button } from "@/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";

const FORMS = {
	birth: { label: "Kelahiran", to: "/admin/kependudukan/peristiwa/kelahiran" },
	death: { label: "Kematian", to: "/admin/kependudukan/peristiwa/kematian" },
	arrival: {
		label: "Kedatangan",
		to: "/admin/kependudukan/peristiwa/kedatangan",
	},
	departure: {
		label: "Kepindahan",
		to: "/admin/kependudukan/peristiwa/kepindahan",
	},
	regroup: {
		label: "Pisah atau gabung keluarga",
		to: "/admin/kependudukan/peristiwa/pisah",
	},
} as const satisfies Record<string, { label: string; to: LinkProps["to"] }>;

export type RecordForm = keyof typeof FORMS;

/** The ways to a form, in a menu; `of` is whom it starts with. */
export function RecordItems({
	forms,
	of,
}: Readonly<{ forms: readonly RecordForm[]; of: EventSearch }>) {
	return forms.map((form) => {
		const { label, to } = FORMS[form];
		return (
			<DropdownMenuItem key={form} render={<Link to={to} search={of} />}>
				{label}
			</DropdownMenuItem>
		);
	});
}

/** "Catat perubahan", for whoever may, once the first data is locked. */
export function RecordMenu(
	props: Readonly<{
		forms: readonly RecordForm[];
		of?: EventSearch;
		/** More items, below the forms. */
		children?: ReactNode;
	}>,
) {
	const { forms, of = {}, children } = props;
	if (!useCanRecord() || forms.length === 0) return null;
	return (
		<DropdownMenu>
			<DropdownMenuTrigger render={<Button type="button" />}>
				Catat perubahan
				<ChevronDownIcon data-icon="inline-end" />
			</DropdownMenuTrigger>
			<DropdownMenuContent align="end" className="min-w-56">
				<RecordItems forms={forms} of={of} />
				{children}
			</DropdownMenuContent>
		</DropdownMenu>
	);
}
