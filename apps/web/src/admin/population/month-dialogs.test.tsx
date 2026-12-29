import { expect, it, rs } from "@rstest/core";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	createMemoryHistory,
	createRootRoute,
	createRouter,
	RouterContextProvider,
} from "@tanstack/react-router";
import {
	Children,
	type ComponentProps,
	type ComponentType,
	isValidElement,
	type ReactNode,
} from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { SudoProvider } from "@/admin/sudo";
import type { MonthDetail } from "@/api/generated/model";
import { getGetSignersQueryKey } from "@/api/generated/population/population";
import { Dialog } from "@/components/ui/dialog";
import { TextField } from "./change-fields";
import { CloseForm } from "./close-dialog";
import { monthDetail, monthLine } from "./month-fixture";
import { NotAddingUp } from "./month-page";
import { ReopenForm } from "./reopen-dialog";
import { SendForm } from "./send-dialog";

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

it("says that sending publishes the month's figures", () => {
	// The guard against leaving asks the router.
	const router = createRouter({
		routeTree: createRootRoute(),
		history: createMemoryHistory(),
	});
	const html = textOf(
		<RouterContextProvider router={router}>
			<SudoProvider>
				<SendForm detail={monthDetail()} onClose={none} onChanged={none} />
			</SudoProvider>
		</RouterContextProvider>,
	);
	expect(html).toContain("Angka penduduk bulan ini lalu tampil di situs desa.");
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

/** The props of the first `type` in `node`, to reach its handlers. */
function propsOf<P>(node: ReactNode, type: ComponentType<P>): P | null {
	for (const child of Children.toArray(node)) {
		if (!isValidElement<{ children?: ReactNode }>(child)) continue;
		if (child.type === type) return child.props as P;
		const inside = propsOf(child.props.children, type);
		if (inside) return inside;
	}
	return null;
}

/**
 * The send form, filled in while it is rendered, as there is no DOM to type in:
 * the date is typed, and by the next render the page has read `again`.
 */
function FilledSendForm({
	shown,
	again,
	filled,
}: Readonly<{
	shown: MonthDetail;
	again: MonthDetail;
	filled: { form?: ComponentProps<"form"> };
}>) {
	const element = SendForm({
		detail: filled.form ? again : shown,
		onClose: none,
		onChanged: none,
	});
	const date = propsOf(element, TextField);
	if (date?.value === "") date.onChange("05-12-2026");
	filled.form = element.props as ComponentProps<"form">;
	return element;
}

it("sends the closing that was shown, also when the month was closed again", async () => {
	const shown = monthDetail({
		line: monthLine({ month: "2026-11-01", state: "closed" }),
		closed_at: "2026-12-02T03:00:00.000001Z",
	});
	const again = { ...shown, closed_at: "2026-12-04T03:00:00Z" };
	let post: (body: unknown) => void = none;
	const posted = new Promise((resolve) => {
		post = resolve;
	});
	const fetching = rs
		.spyOn(globalThis, "fetch")
		.mockImplementation(async (_url, init) => {
			if (init?.method !== "POST") return Response.json(again);
			post(JSON.parse(String(init.body)));
			return new Response(null, { status: 204 });
		});
	// The guard against leaving asks the router.
	const router = createRouter({
		routeTree: createRootRoute(),
		history: createMemoryHistory(),
	});
	const filled: { form?: ComponentProps<"form"> } = {};
	try {
		renderToStaticMarkup(
			<QueryClientProvider client={new QueryClient()}>
				<RouterContextProvider router={router}>
					<SudoProvider>
						<Dialog open>
							<FilledSendForm shown={shown} again={again} filled={filled} />
						</Dialog>
					</SudoProvider>
				</RouterContextProvider>
			</QueryClientProvider>,
		);
		type Submit = NonNullable<ComponentProps<"form">["onSubmit"]>;
		filled.form?.onSubmit?.({ preventDefault: none } as Parameters<Submit>[0]);
		expect(await posted).toEqual({
			sent_on: "2026-12-05",
			closed_at: shown.closed_at,
			note: null,
		});
	} finally {
		fetching.mockRestore();
	}
});
