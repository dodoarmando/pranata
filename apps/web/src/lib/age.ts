/** Full years on `today`; both are "YYYY-MM-DD". */
export function ageOn(birthDate: string, today: string): number {
	const years = Number(today.slice(0, 4)) - Number(birthDate.slice(0, 4));
	// Month and day compare as text.
	return today.slice(5) < birthDate.slice(5) ? years - 1 : years;
}
