import { expect, it } from "@rstest/core";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { getGetSignersQueryKey } from "@/api/generated/population/population";
import { Dialog } from "@/components/ui/dialog";
import { CloseForm } from "./close-dialog";
import { monthDetail, monthLine } from "./month-fixture";
import { NotAddingUp } from "./month-page";
import { ReopenForm } from "./reopen-dialog";

const none = () => {};

/** The words of a dialog, with `signers` as the API's answer. */
function textOf(form: ReactNode, signers?: object): string {
	const client = new QueryClient();
	if (signers) client.setQueryData(getGetSignersQueryKey(), signers);
	return renderToStaticMarkup(
		<QueryClientProvider client={client}>
			<Dialog open>{form}</Dialog>
		</QueryClientProvider>,
	);
}

const close = (
	<CloseForm
		detail={monthDetail({ line: monthLine({ ended: true, can: ["close"] }) })}
		onClose={none}
		onChanged={none}
	/>
);

it("says what closing does, and asks for the signers and the paper", () => {
	const html = textOf(close, {
		village_head: {
			tenure: "t1",
			name: "Karto",
			title: "Kepala Desa",
			kind: "appointee",
		},
		secretary: null,
		others: [],
	});
	expect(html).toContain("Tutup Desember 2026?");
	expect(html).toContain(
		"Buku bulan ini dicetak dan disimpan. Selama belum ditandai terkirim, bulan ini masih dapat dibuka lagi.",
	);
	expect(html).toContain("127 orang dalam 41 KK");
	expect(html).toMatch(/selected=""[^>]*>Karto, Pj\. Kepala Desa</);
	expect(html).toMatch(/selected=""[^>]*>Belum ada, tulis tangan</);
	expect(html).toContain("F4 (21,5 × 33 cm)");
	expect(html).toMatch(/<button[^>]*type="submit"(?![^>]*disabled="")/);
});

it("does not close a month before it knows who signs", () => {
	expect(textOf(close)).toMatch(/<button[^>]*disabled=""[^>]*>Tutup bulan</);
});

it("says that reopening removes the stored prints", () => {
	const html = textOf(<ReopenForm month="2026-12-01" onClose={none} />);
	expect(html).toContain("Buka lagi Desember 2026?");
	expect(html).toContain("Cetakan bulan ini yang tersimpan akan dihapus.");
});

it("says what to do about a difference, and nothing without one", () => {
	const html = renderToStaticMarkup(
		<NotAddingUp detail={monthDetail({ difference: 3 })} />,
	);
	expect(html).toContain('role="alert"');
	expect(html).toContain("3 orang terhitung berbeda");
	expect(html).toContain("Hubungi pengelola server");
	expect(renderToStaticMarkup(<NotAddingUp detail={monthDetail()} />)).toBe("");
});
