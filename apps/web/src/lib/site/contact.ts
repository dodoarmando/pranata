// Links to the office's numbers, which are stored as staff typed them:
// digits, perhaps with spaces, dashes or a leading plus.

export function telHref(phone: string): string {
	return `tel:${phone.replace(/[^\d+]/g, "")}`;
}

// wa.me takes the number in international form without its plus: a leading 0
// stands for Indonesia's 62.
export function whatsappHref(phone: string): string {
	return `https://wa.me/${phone.replace(/\D/g, "").replace(/^0/, "62")}`;
}
