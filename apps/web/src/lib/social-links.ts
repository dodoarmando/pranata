import type { SocialKind } from "@/api/generated/model";

// Mirrors SocialKind::hosts in apps/api/src/village/settings.rs, so each field
// can say what is wrong with it; the API judges the links as a whole.
const HOSTS: Record<SocialKind, readonly string[]> = {
	facebook: ["facebook.com", "fb.com"],
	instagram: ["instagram.com"],
	youtube: ["youtube.com", "youtu.be"],
	tiktok: ["tiktok.com"],
	x: ["x.com", "twitter.com"],
};

export const SOCIAL_EXAMPLES: Record<SocialKind, string> = {
	facebook: "facebook.com/namahalaman",
	instagram: "instagram.com/namaakun",
	youtube: "youtube.com/@namakanal",
	tiktok: "tiktok.com/@namaakun",
	x: "x.com/namaakun",
};

/** The address with https:// put in front when only that is missing. */
export function withHttps(typed: string): string {
	const value = typed.trim();
	return /^[a-z0-9-]+(\.[a-z0-9-]+)+(\/|$)/i.test(value)
		? `https://${value}`
		: value;
}

/** Whether an address is an https one on the network's own site. */
export function isSocialLink(kind: SocialKind, address: string): boolean {
	if (!URL.canParse(address)) return false;
	const { protocol, hostname } = new URL(address);
	return (
		protocol === "https:" &&
		HOSTS[kind].includes(hostname.replace(/^(www|m)\./, ""))
	);
}
