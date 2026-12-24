import type { PublicContact } from "@/api/public/model";
import { ContactRow } from "@/components/site/contact-row";
import { keyed } from "@/lib/site/keys";
import { HomeSection } from "./section";

export type HomeContact = PublicContact & { category: string };

// The first Important Contacts, each a tap to call.
export function ImportantContacts({
	items,
}: Readonly<{ items: HomeContact[] }>) {
	if (!items.length) return null;
	return (
		<HomeSection
			id="kontak-judul"
			title="Kontak penting"
			more={["/kontak", "Semua kontak"]}
			className="is-ruled"
		>
			<ul className="site-list">
				{keyed(items, (contact) => `${contact.name}${contact.tel}`).map(
					({ key, item }) => (
						<ContactRow key={key} contact={item} note={item.category} />
					),
				)}
			</ul>
		</HomeSection>
	);
}
