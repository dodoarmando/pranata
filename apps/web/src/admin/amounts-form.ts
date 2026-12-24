import { useMemo, useState } from "react";
import {
	isLineKey,
	LINE_KEYS,
	type LineKey,
	type LineValues,
} from "@/lib/apbdes";
import { messageFor } from "@/lib/errors";
import { formatPlain, parseRupiah } from "@/lib/rupiah";

export type FieldErrors = Partial<Record<LineKey, string>>;

export function useAmountsForm(initial: LineValues) {
	const [text, setText] = useState<Record<LineKey, string>>(() =>
		texts(initial),
	);
	const [errors, setErrors] = useState<FieldErrors>({});

	// What is typed so far; a line that does not parse counts as 0 until fixed.
	const values = useMemo(
		() =>
			Object.fromEntries(
				LINE_KEYS.map((key) => [key, parseRupiah(text[key]) ?? 0]),
			) as LineValues,
		[text],
	);

	function change(key: LineKey, value: string) {
		setText((current) => ({ ...current, [key]: value }));
		setErrors((current) => ({ ...current, [key]: undefined }));
	}

	// A line at 0 empties, so what is typed next is not joined to the 0.
	function focus(key: LineKey) {
		setText((current) =>
			current[key] === "0" ? { ...current, [key]: "" } : current,
		);
	}

	function blur(key: LineKey) {
		const parsed = parseRupiah(text[key]);
		if (parsed === null) {
			setErrors((current) => ({
				...current,
				[key]: messageFor("rupiah_invalid"),
			}));
		} else {
			setText((current) => ({ ...current, [key]: formatPlain(parsed) }));
		}
	}

	// True when every line parses; marks the ones that do not.
	function check(): boolean {
		const next: FieldErrors = {};
		for (const key of LINE_KEYS) {
			if (parseRupiah(text[key]) === null) {
				next[key] = messageFor("rupiah_invalid");
			}
		}
		setErrors(next);
		return Object.keys(next).length === 0;
	}

	// Shows the API's field errors (`amounts.income.pad`) under their inputs.
	function show(problem: { field: string; code: string }[] | undefined) {
		const next: FieldErrors = {};
		for (const item of problem ?? []) {
			const key = item.field.replace(/^amounts\./, "");
			if (isLineKey(key)) next[key] ??= messageFor(item.code);
		}
		setErrors(next);
	}

	function reset(next: LineValues) {
		setText(texts(next));
		setErrors({});
	}

	return { text, values, errors, change, focus, blur, check, show, reset };
}

export type AmountsForm = ReturnType<typeof useAmountsForm>;

function texts(values: LineValues): Record<LineKey, string> {
	return Object.fromEntries(
		LINE_KEYS.map((key) => [key, formatPlain(values[key])]),
	) as Record<LineKey, string>;
}
