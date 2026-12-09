import { useEffect } from "react";
import { installYoutubeFacade } from "@/lib/youtube-facade";

// The server-rendered HTML of a rich text body (D-17: sanitized by the API's
// allowlist). Its video facades turn into the player only on a click (D-20).
export function RichText({ html }: Readonly<{ html: string }>) {
	useEffect(installYoutubeFacade, []);
	return (
		<div
			className="site-prose"
			// biome-ignore lint/security/noDangerouslySetInnerHtml: the API renders and sanitizes this HTML against an allowlist.
			dangerouslySetInnerHTML={{ __html: html }}
		/>
	);
}
