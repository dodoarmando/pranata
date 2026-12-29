import { expect, it } from "@rstest/core";
import { renderToStaticMarkup } from "react-dom/server";
import type { SignerChoice, Signers } from "@/api/generated/model";
import { SignerFields, signing } from "./signer-fields";

const signer = (
	tenure: string,
	name: string,
	title: string,
	kind: SignerChoice["kind"] = "definitive",
): SignerChoice => ({ tenure, name, title, kind });

const head = signer("t1", "Karto", "Kepala Desa", "acting");
const secretary = signer("t2", "Rini", "Sekretaris Desa");
const other = signer("t3", "Budi", "Kaur Umum");
const everyone: Signers = { village_head: head, secretary, others: [other] };

it("signs with whom the API names unless another is chosen", () => {
	expect(signing(everyone, {})).toEqual({
		village_head: "t1",
		secretary: "t2",
	});
	expect(signing(everyone, { secretary: "t3" })).toEqual({
		village_head: "t1",
		secretary: "t3",
	});
	// Whose Tenure has ended by now.
	expect(signing(everyone, { secretary: "t9" }).secretary).toBe("t2");
});

it("leaves a line to sign on where nobody holds the Position", () => {
	const nobody = { others: [other] };
	expect(signing(nobody, {})).toEqual({ village_head: null, secretary: null });
	const html = renderToStaticMarkup(
		<SignerFields signers={nobody} chosen={{}} onChange={() => {}} />,
	);
	expect(html).toContain("Belum ada, tulis tangan");
});

it("says who signs where and as what", () => {
	const html = renderToStaticMarkup(
		<SignerFields signers={everyone} chosen={{}} onChange={() => {}} />,
	);
	expect(html).toMatch(/<label[^>]*>Tanda tangan kiri: kepala desa<\/label>/);
	expect(html).toMatch(/<label[^>]*>Tanda tangan kanan: sekretaris<\/label>/);
	expect(html).toMatch(/selected=""[^>]*>Karto, Plt\. Kepala Desa</);
	expect(html).toMatch(/selected=""[^>]*>Rini, Sekretaris Desa</);
	expect(html).not.toContain("tulis tangan");
});
