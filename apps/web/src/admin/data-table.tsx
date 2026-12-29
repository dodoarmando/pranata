import type { ReactNode } from "react";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { useIsMobile } from "@/hooks/use-mobile";

export interface DataColumn<Row> {
	header: string;
	// Null when the row has nothing to say here: the table shows a dash, the
	// phone's list leaves the column out.
	cell: (row: Row, index: number) => ReactNode;
	// On a phone the value stands without its column's header; `labelled`
	// writes the header before it, for a value that says little by itself.
	labelled?: boolean;
	// Controls, not data: on a phone they go beside the row's menu.
	control?: boolean;
	// The column's width in the table, such as "w-40", where several tables
	// stand under each other.
	width?: string;
}

// The rows of an admin screen. A desktop gets a table. A phone is too narrow
// for one: its columns would leave the status and the menu out of sight, so
// it gets a list, with the first column as title and the others under it.
export function DataTable<Row>({
	rows,
	rowKey,
	columns,
	select,
	menu,
}: Readonly<{
	rows: readonly Row[];
	rowKey: (row: Row) => string;
	columns: readonly DataColumn<Row>[];
	// The checkbox that chooses the row, before everything else.
	select?: (row: Row) => ReactNode;
	// The row's menu, always in reach.
	menu?: (row: Row, index: number) => ReactNode;
}>) {
	const phone = useIsMobile();
	const [title, ...rest] = columns;

	if (phone) {
		const facts = rest.filter((column) => !column.control);
		const controls = rest.filter((column) => column.control);
		return (
			<ul className="divide-y border-y text-sm">
				{rows.map((row, index) => (
					// `relative`, so that a title's link can cover the whole row.
					<li
						key={rowKey(row)}
						className="relative flex items-start gap-2 py-3"
					>
						{select ? (
							<div className="relative flex h-5 shrink-0 items-center pr-1">
								{select(row)}
							</div>
						) : null}
						<div className="grid min-w-0 flex-1 gap-2">
							{title?.cell(row, index)}
							<div className="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-muted-foreground empty:hidden">
								{facts.map((column) => {
									const value = column.cell(row, index);
									return value === null || value === undefined ? null : (
										<span key={column.header} className="wrap-anywhere">
											{column.labelled ? `${column.header}: ` : null}
											{value}
										</span>
									);
								})}
							</div>
						</div>
						<div className="relative flex shrink-0 items-center">
							{controls.map((column) => (
								<span key={column.header} className="flex">
									{column.cell(row, index)}
								</span>
							))}
							{menu?.(row, index)}
						</div>
					</li>
				))}
			</ul>
		);
	}

	return (
		<Table>
			<TableHeader>
				<TableRow>
					{select ? (
						<TableHead className="w-10">
							<span className="sr-only">Pilih</span>
						</TableHead>
					) : null}
					{columns.map((column) => (
						<TableHead key={column.header} className={column.width}>
							{column.header}
						</TableHead>
					))}
					{menu ? (
						<TableHead className="w-10">
							<span className="sr-only">Aksi</span>
						</TableHead>
					) : null}
				</TableRow>
			</TableHeader>
			<TableBody>
				{rows.map((row, index) => (
					<TableRow key={rowKey(row)}>
						{select ? <TableCell>{select(row)}</TableCell> : null}
						{columns.map((column) => (
							<TableCell key={column.header}>
								{column.cell(row, index) ?? (
									<span className="text-muted-foreground">—</span>
								)}
							</TableCell>
						))}
						{menu ? (
							<TableCell className="text-right whitespace-nowrap">
								{menu(row, index)}
							</TableCell>
						) : null}
					</TableRow>
				))}
			</TableBody>
		</Table>
	);
}
