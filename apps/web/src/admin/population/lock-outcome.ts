import { monthName } from "@/admin/population/months";

/**
 * What a refused lock means when the data turns out to be locked already.
 * With the month that was sent it was one's own, whose answer was lost: null.
 */
export async function otherLock(
	sent: string,
	refusal: unknown,
	read: () => Promise<{ first_month?: string | null }>,
): Promise<string | null> {
	const { first_month } = await read();
	// Undone again by now.
	if (!first_month) throw refusal;
	if (first_month === sent) return null;
	return `Data awal sudah dikunci orang lain. Bulan pertama: ${monthName(first_month)}.`;
}
