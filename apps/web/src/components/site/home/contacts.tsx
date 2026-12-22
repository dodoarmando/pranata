import type { PublicContact } from "@/api/public/model";
import { IconPhone } from "@/components/site/icons/phone";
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
		>
			<ul className="home-rows">
				{keyed(items, (contact) => `${contact.name}${contact.tel}`).map(
					({ key, item: contact }) => (
						<li key={key} className="home-card">
							<div>
								<h3>{contact.name}</h3>
								<p>{contact.category}</p>
							</div>
							<a
								href={contact.tel}
								aria-label={`Telepon ${contact.name}, ${contact.phone}`}
								className="site-btn site-btn-outline"
							>
								<IconPhone />
								{contact.phone}
							</a>
						</li>
					),
				)}
			</ul>
		</HomeSection>
	);
}
