import type { PublicContact } from "@/api/public/model";
import { IconPhone } from "@/components/site/icons/phone";

type ContactRowProps = {
	contact: PublicContact;
	// Under the name: what it is for.
	note?: string | null;
};

// One Important Contact, a tap to call: the home page's and the contact
// page's.
export function ContactRow({ contact, note }: ContactRowProps) {
	return (
		<li className="site-row">
			<div>
				<h3>{contact.name}</h3>
				{note ? <p>{note}</p> : null}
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
	);
}
