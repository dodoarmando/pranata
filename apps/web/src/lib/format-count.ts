const COUNT = new Intl.NumberFormat("id-ID");

/** "4.210" */
export function formatCount(count: number): string {
	return COUNT.format(count);
}
