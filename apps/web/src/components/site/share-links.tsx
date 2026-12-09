import { useState } from "react";
import { IconLink } from "@/components/site/icons/link";
import { IconShare } from "@/components/site/icons/share";
import { SiteButton } from "@/components/ui/site";

type ShareLinksProps = { title: string; url: string };

// Share links: WhatsApp and Facebook are plain links (third-party only once
// clicked, D-20); "Salin tautan" is the one bit of script.
export function ShareLinks({ title, url }: ShareLinksProps) {
	const [message, setMessage] = useState("");
	const whatsapp = `https://wa.me/?text=${encodeURIComponent(`${title} ${url}`)}`;
	const facebook = `https://www.facebook.com/sharer/sharer.php?u=${encodeURIComponent(url)}`;

	const copy = () => {
		const failed = () => setMessage("Tautan tidak dapat disalin.");
		// Browsers offer no clipboard on an insecure origin.
		if (!navigator.clipboard) return failed();
		navigator.clipboard
			.writeText(url)
			.then(() => setMessage("Tautan disalin."), failed);
	};

	return (
		<div className="site-share">
			<span>Bagikan</span>
			<a
				href={whatsapp}
				target="_blank"
				rel="noopener noreferrer"
				className="site-btn site-btn-outline"
			>
				<IconShare />
				WhatsApp
			</a>
			<a
				href={facebook}
				target="_blank"
				rel="noopener noreferrer"
				className="site-btn site-btn-outline"
			>
				<IconShare />
				Facebook
			</a>
			<SiteButton variant="outline" onClick={copy}>
				<IconLink />
				Salin tautan
			</SiteButton>
			<span role="status" aria-live="polite" className="sr-only">
				{message}
			</span>
		</div>
	);
}
