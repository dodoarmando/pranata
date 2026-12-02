import type {
	ContentKind,
	ContentStatus,
	PageMenu,
	Permission,
} from "@/api/generated/model";
import { MONTHS } from "./audit-time";

export const STATUS_LABELS: Record<ContentStatus, string> = {
	draft: "Draf",
	submitted: "Diajukan",
	published: "Terbit",
};

export const KIND_LABELS: Record<ContentKind, string> = {
	news_post: "Berita",
	announcement: "Pengumuman",
	event: "Agenda",
	page: "Halaman",
	album: "Album",
	important_contact: "Kontak penting",
	transparency_document: "Dokumen transparansi",
};

// The fixed public menus a Page sits under, in the order of the navigation.
export const PAGE_MENU_LABELS: Record<PageMenu, string> = {
	profile: "Profil",
	government: "Pemerintahan",
	village_data: "Data Desa",
	information: "Informasi",
};

// The first segment of a slugged kind's public address (D-25).
export const SLUG_PREFIX: Partial<Record<ContentKind, string>> = {
	news_post: "berita",
	announcement: "pengumuman",
	event: "agenda",
	page: "halaman",
	album: "galeri",
};

// "14 Nov 2026" in the Village's time zone (an IANA name).
export function formatDay(iso: string, timeZone: string): string {
	const formatted = new Intl.DateTimeFormat("en-GB", {
		timeZone,
		year: "numeric",
		month: "numeric",
		day: "numeric",
	}).formatToParts(new Date(iso));
	const get = (type: string) =>
		formatted.find((part) => part.type === type)?.value ?? "";
	return `${Number(get("day"))} ${MONTHS[Number(get("month")) - 1]} ${get("year")}`;
}

// "10.42" in the Village's time zone.
export function formatClock(iso: string, timeZone: string): string {
	const formatted = new Intl.DateTimeFormat("en-GB", {
		timeZone,
		hour: "2-digit",
		minute: "2-digit",
		hourCycle: "h23",
	}).formatToParts(new Date(iso));
	const get = (type: string) =>
		formatted.find((part) => part.type === type)?.value ?? "";
	return `${get("hour")}.${get("minute")}`;
}

export type Action =
	| "save"
	| "submit"
	| "publish"
	| "withdraw"
	| "unpublish"
	| "delete";

// What the buttons offer, mirroring `content::workflow` in the API (D-23,
// D-31). The API stays the authority: this only decides what to show.
export function availableActions(
	item: { status: ContentStatus; author_id: string },
	me: { id: string; permissions: readonly Permission[] },
): Action[] {
	const write = me.permissions.includes("content.write");
	const publish = me.permissions.includes("content.publish");
	const own = me.id === item.author_id;
	const unpublished = item.status !== "published";
	const canEdit = publish || (write && own && unpublished);

	const actions: Action[] = [];
	if (canEdit) actions.push("save");
	if ((write || publish) && own && item.status === "draft") {
		actions.push("submit");
	}
	if (publish && unpublished) actions.push("publish");
	if ((write || publish) && (own || publish) && item.status === "submitted") {
		actions.push("withdraw");
	}
	if (publish && !unpublished) actions.push("unpublish");
	if (canEdit) actions.push("delete");
	return actions;
}
