import type { ReactNode } from "react";
import { monthPath } from "@/admin/population/months";
import { PrintButton, type PrintForm } from "@/admin/population/print-dialog";
import type { MonthLine, SignedPaper } from "@/api/generated/model";

/**
 * A book of one month. An open month is laid out now, for the paper and the
 * signers of the User; of any other the stored print is given as it was signed.
 */
export function MonthPrint({
	label,
	line,
	print,
	children,
}: Readonly<{
	label: string;
	line: MonthLine;
	print: (month: string, signed: SignedPaper) => Promise<Blob>;
	children?: (form: PrintForm) => ReactNode;
}>) {
	const isOpen = line.state === "open";
	return (
		<PrintButton
			label={label}
			asks={isOpen ? "paper and signers" : "nothing"}
			note={
				isOpen
					? "Bulan ini belum ditutup, jadi dicetak dengan tulisan KONSEP."
					: "Cetakan yang disimpan saat bulan ini ditutup."
			}
			print={(paper, signers) =>
				print(monthPath(line.month), isOpen ? { paper, ...signers } : {})
			}
		>
			{children}
		</PrintButton>
	);
}
