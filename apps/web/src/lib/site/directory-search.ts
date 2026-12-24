import type {
	PublicContact,
	PublicContactGroup,
	PublicGovernment,
	PublicHolder,
} from "@/api/public/model";

export type DirectoryHits = {
	contacts: PublicContact[];
	people: { name: string; title: string }[];
};

const MAX = 5;

const plain = (text: string) =>
	text
		.normalize("NFD")
		.replace(/\p{Diacritic}/gu, "")
		.toLowerCase();

/**
 * Who a visitor may be looking for: the Important Contacts and the holders of
 * Positions whose words hold every word of the query. The search API covers
 * what is written on the site (D-18); a phone number or an official is not an
 * article, yet "bidan" and "kepala dusun" are what people type.
 */
export function searchDirectory(
	query: string,
	groups: PublicContactGroup[],
	government: PublicGovernment | null,
): DirectoryHits {
	const words = plain(query).split(/\s+/).filter(Boolean);
	const holds = (...texts: (string | null | undefined)[]) => {
		const all = plain(texts.filter(Boolean).join(" "));
		return words.every((word) => all.includes(word));
	};
	if (!words.length) return { contacts: [], people: [] };
	const holders: (PublicHolder | null | undefined)[] = government
		? [government.head, ...government.officials]
		: [];
	return {
		contacts: groups
			.flatMap((group) =>
				group.contacts.filter((contact) =>
					holds(contact.name, contact.description, group.category.name),
				),
			)
			.slice(0, MAX),
		people: holders
			.flatMap((holder) =>
				holder?.official && holds(holder.official.name, holder.title)
					? [{ name: holder.official.name, title: holder.title }]
					: [],
			)
			.slice(0, MAX),
	};
}

/**
 * An excerpt without the title it starts with: the title stands right above
 * it in the list.
 */
export function withoutTitle(excerpt: string, title: string): string {
	return excerpt.startsWith(title)
		? excerpt.slice(title.length).trimStart()
		: excerpt;
}
