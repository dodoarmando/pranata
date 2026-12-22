import { describe, expect, it } from "@rstest/core";
import { isValidElement, type ReactNode } from "react";
import type { PublicDocument } from "@/api/public/model";
import { HeadWelcome } from "./head-welcome";
import { type HomeContact, ImportantContacts } from "./home/contacts";
import { LatestDocuments } from "./home/documents";

// The keys of every list in an element tree, one array per list. Nested
// components are not rendered: these lists sit in the returned tree itself.
function listKeys(node: ReactNode, found: (string | null)[][] = []) {
	if (Array.isArray(node)) {
		const keys = node.filter(isValidElement).map((child) => child.key);
		if (keys.length > 1) found.push(keys);
		for (const child of node) listKeys(child, found);
	} else if (isValidElement<{ children?: ReactNode }>(node)) {
		listKeys(node.props.children, found);
	}
	return found;
}

// The one list of two items has two different keys.
function expectUniqueKeys(tree: ReactNode) {
	const lists = listKeys(tree).filter((keys) => keys.every(Boolean));
	expect(lists).toHaveLength(1);
	expect(new Set(lists[0]).size).toBe(2);
}

describe("lists whose key text can repeat", () => {
	it("home documents sharing a file have unique keys", () => {
		const doc = (title: string) =>
			({
				title,
				fiscal_year: 2026,
				file: { url: "/media/same.pdf", name: "same.pdf", bytes: 1 },
			}) as PublicDocument;
		expectUniqueKeys(LatestDocuments({ items: [doc("a"), doc("b")] }));
	});

	it("home contacts with one name and number have unique keys", () => {
		const contact = {
			name: "Ambulans",
			phone: "0812",
			tel: "tel:0812",
			category: "Darurat",
		} as HomeContact;
		expectUniqueKeys(ImportantContacts({ items: [contact, { ...contact }] }));
	});

	it("welcome paragraphs that read the same have unique keys", () => {
		expectUniqueKeys(
			HeadWelcome({
				welcome: {
					paragraphs: ["Salam.", "Salam."],
					portrait: null,
					signer: null,
				},
				zone: "Asia/Jakarta",
			}),
		);
	});
});
