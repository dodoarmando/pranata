// "0,4500° LS, 101,6500° BT".
export function coordinates(lat: number, lng: number): string {
	const part = (n: number) => Math.abs(n).toFixed(4).replace(".", ",");
	return `${part(lat)}° ${lat < 0 ? "LS" : "LU"}, ${part(lng)}° BT`;
}
