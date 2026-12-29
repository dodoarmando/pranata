import { type KeyboardEvent, useCallback, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { FieldErrors } from "@/admin/population/family-draft";
import type { ApiError } from "@/api/fetcher";

export const CORRECT_FIRST =
	"Belum tersimpan. Perbaiki dulu isian yang ditandai.";

/** What the API found wrong, by its field: the first thing of each. */
export function fieldErrorsOf(error: ApiError): Record<string, string> {
	const wrong: Record<string, string> = {};
	for (const { field, code } of error.problem?.errors ?? []) {
		wrong[field] ??= code;
	}
	return wrong;
}

/**
 * What is wrong with the fields of a form. Its controls are named as the API
 * names their fields.
 */
export function useFormErrors(initial: () => FieldErrors = () => ({})) {
	const form = useRef<HTMLFormElement>(null);
	const [errors, setErrors] = useState(initial);

	const setError = useCallback((field: string, code: string | null) => {
		setErrors((all) => {
			if ((all[field] ?? null) === code) return all;
			const { [field]: _, ...others } = all;
			return code ? { ...others, [field]: code } : others;
		});
	}, []);

	/**
	 * Shows what is wrong and puts the cursor on the first of it, or else on the
	 * button. `also` changes what else has to be on screen by then.
	 */
	function show(wrong: FieldErrors, also?: () => void) {
		flushSync(() => {
			setErrors(wrong);
			also?.();
		});
		const controls = [...(form.current?.elements ?? [])];
		// A person of another Family is told apart by their name.
		const first = controls.find((control) => {
			const name = control.getAttribute("name") ?? "";
			return name in wrong || name.replace(/\.name$/, ".id") in wrong;
		});
		// Who is the head is asked of everyone; the first one will do.
		const target =
			first ??
			("members" in wrong
				? form.current?.elements.namedItem("members.0.relationship")
				: null) ??
			("movers" in wrong
				? controls.find((control) =>
						control.getAttribute("name")?.startsWith("movers."),
					)
				: null) ??
			controls.find((control) => control.matches("[type=submit]"));
		if (target instanceof HTMLElement) target.focus();
	}

	/** Whether the form has a place for one of these, or only a line for all. */
	const hasField = (wrong: FieldErrors) =>
		Object.keys(wrong).some(
			(field) =>
				field === "members" ||
				field === "movers" ||
				/^members\.\d+\.id$/.test(field) ||
				Boolean(form.current?.elements.namedItem(field)),
		);

	return { form, errors, setErrors, setError, show, hasField };
}

/**
 * Enter goes on to the next field, as in a spreadsheet. A browser would save
 * the form from any field, with half of it filled in.
 */
export function enterGoesOn(event: KeyboardEvent<HTMLFormElement>): void {
	const { target } = event;
	if (
		event.key !== "Enter" ||
		!(target instanceof HTMLInputElement || target instanceof HTMLSelectElement)
	) {
		return;
	}
	event.preventDefault();
	const controls = [...event.currentTarget.elements].filter(
		(control) => control instanceof HTMLElement && control.tabIndex >= 0,
	);
	const next = controls[controls.indexOf(target) + 1];
	if (next instanceof HTMLElement) next.focus();
	if (next instanceof HTMLInputElement) next.select();
}
