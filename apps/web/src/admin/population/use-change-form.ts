import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
	type FormEvent,
	type ReactNode,
	useEffect,
	useRef,
	useState,
} from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import { errorMessage } from "@/admin/government/error-message";
import { emptyHeader, type HeaderDraft } from "@/admin/population/event-draft";
import type { FieldErrors } from "@/admin/population/family-draft";
import { refreshPopulation } from "@/admin/population/forget";
import {
	CORRECT_FIRST,
	fieldErrorsOf,
	useFormErrors,
} from "@/admin/population/use-form-errors";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError, errorCode } from "@/api/fetcher";
import type { ChangeDetail, ChangeHeader } from "@/api/generated/model";
import { getChange } from "@/api/generated/population/population";
import { messageFor } from "@/lib/errors";

const TIMEOUT_MS = 30_000;

// What the API says of the date without naming its field.
const OF_THE_DATE = new Set(["event_date_future", "event_date_too_early"]);

const STALE =
	"Data keluarga ini baru saja diubah orang lain. Periksa lagi, lalu tekan Simpan.";

interface Saved {
	change: ChangeDetail;
	// False when an earlier save had got in, and the form was changed since.
	asSent: boolean;
}

export interface ChangeFormState {
	form: ReturnType<typeof useFormErrors>["form"];
	header: HeaderDraft;
	setHeader: (change: Partial<Omit<HeaderDraft, "id">>) => void;
	errors: FieldErrors;
	setErrors: (errors: FieldErrors) => void;
	setError: (field: string, code: string | null) => void;
	submit: (event: FormEvent) => void;
	/** While it is being saved, and from then on: it records one change. */
	pending: boolean;
	/** Why it is not saved, when a field alone does not say it. */
	failure: string | null;
	/** The change that is in the way. */
	inTheWay: string | null;
	guard: ReactNode;
}

function wrongOf(error: ApiError): Record<string, string> {
	const wrong = fieldErrorsOf(error);
	if (OF_THE_DATE.has(error.code)) wrong["header.happened_on"] = error.code;
	if (wrong["header.happened_on"] === "invalid") {
		wrong["header.happened_on"] = "before_birth";
	}
	for (const people of ["members", "movers"]) {
		if (wrong[people] === "too_many_items") {
			delete wrong[people];
			wrong.family = "too_many_members";
		}
	}
	return wrong;
}

/**
 * Saves the form of one dated change. The form pins the Families as it read
 * them and sends the same again after a lost answer, so that it is one change;
 * only a `stale_write` makes it read them anew. Once it is saved it stays held
 * until it is gone, as the screen that follows may take a while to come.
 */
export function useChangeForm<Input extends { header: ChangeHeader }>(
	options: Readonly<{
		/** What the User filled in besides the header, for the guard. */
		draft: unknown;
		/** What is sent once `errors` is empty. */
		read: (header: HeaderDraft) => { input: Input; errors: FieldErrors };
		record: (
			input: Input,
			options: { signal: AbortSignal },
		) => Promise<ChangeDetail>;
		readAgain: () => Promise<unknown>;
		/** What the User is told afterwards. */
		done: string;
		/** Not called once the User has left the form. */
		onSaved: (change: ChangeDetail) => void;
		/** An earlier save got in, and what it holds is not what is on screen. */
		onSavedEarlier: (change: ChangeDetail) => void;
		/** Whom an error is about that no field shows, such as "NIK Budi". */
		about?: (field: string, input: Input) => string | null;
		/** What else the form shows once the API refused it. */
		onRefused?: (wrong: FieldErrors) => void;
	}>,
): ChangeFormState {
	const latest = useRef(options);
	latest.current = options;
	const client = useQueryClient();
	const [header, setHeader] = useState(emptyHeader);
	const [pending, setPending] = useState(false);
	const [isSaved, setIsSaved] = useState(false);
	const [failure, setFailure] = useState<string | null>(null);
	const [inTheWay, setInTheWay] = useState<string | null>(null);
	const { form, errors, setErrors, setError, show, hasField } = useFormErrors();
	const { id: _, ...typed } = header;
	const guard = useUnsavedGuard([typed, options.draft], isSaved ? "saved" : "");
	// What stands in the form now, for `submit`.
	const current = useRef(header);
	current.current = header;
	const mounted = useRef(true);
	useEffect(() => {
		mounted.current = true;
		return () => {
			mounted.current = false;
		};
	}, []);

	const send = useMutation({
		mutationFn: async (input: Input): Promise<Saved> => {
			const signal = AbortSignal.timeout(TIMEOUT_MS);
			try {
				const change = await latest.current.record(input, { signal });
				return { change, asSent: true };
			} catch (error) {
				if (errorCode(error) !== "stale_write") throw error;
				const earlier = await getChange(input.header.id, { signal }).catch(
					(missing) => {
						if (errorCode(missing) === "change_not_found") return null;
						throw missing;
					},
				);
				if (earlier) return { change: earlier, asSent: false };
				await latest.current.readAgain();
				throw error;
			}
		},
		// Offline it fails at once, instead of being sent later behind the
		// User's back.
		networkMode: "always",
		gcTime: 0,
	});

	function refuse(wrong: FieldErrors, why: string, also?: () => void) {
		show(wrong, () => {
			setFailure(why);
			also?.();
		});
	}

	/** The errors that no field shows, each with whom it is about. */
	function unplaced(wrong: FieldErrors, input: Input): string[] {
		return Object.entries(wrong).flatMap(([field, code]) => {
			const whose = latest.current.about?.(field, input);
			return whose ? `${whose}: ${messageFor(code)}` : [];
		});
	}

	function report(error: unknown, input: Input) {
		if (!(error instanceof ApiError)) {
			refuse({}, messageFor("connection_lost"));
			return;
		}
		if (errorCode(error) === "stale_write") {
			refuse({}, STALE);
			return;
		}
		const wrong = wrongOf(error);
		const others = unplaced(wrong, input);
		const why = wrong.family
			? "Belum tersimpan. Baca dulu peringatan di atas isian."
			: hasField(wrong)
				? [CORRECT_FIRST, ...others].join(" ")
				: others.length > 0
					? ["Belum tersimpan.", ...others].join(" ")
					: errorMessage(error);
		refuse(wrong, why, () => {
			setInTheWay(error.problem?.about?.change_id ?? null);
			latest.current.onRefused?.(wrong);
		});
	}

	async function save(input: Input): Promise<void> {
		setPending(true);
		setFailure(null);
		setInTheWay(null);
		let saved: Saved;
		try {
			saved = await send.mutateAsync(input);
		} catch (error) {
			// The fields take no focus while they are held.
			flushSync(() => setPending(false));
			if (mounted.current) report(error, input);
			return;
		}
		setIsSaved(true);
		if (saved.asSent) toast.success(latest.current.done);
		else {
			toast.warning(
				"Penyimpanan sebelumnya ternyata sudah masuk. Yang tercatat adalah isian sebelum Anda ubah. Periksa lagi.",
			);
		}
		refreshPopulation(client);
		if (!mounted.current) return;
		if (saved.asSent) latest.current.onSaved(saved.change);
		else latest.current.onSavedEarlier(saved.change);
	}

	function submit(event: FormEvent) {
		event.preventDefault();
		// A dialog's form lies inside the screen's.
		event.stopPropagation();
		if (pending) return;
		// The press did not take the focus, so the last field is left only now,
		// and what it says is read before the save.
		const { submitter } = event.nativeEvent as SubmitEvent;
		flushSync(() => submitter?.focus());
		const { input, errors: wrong } = latest.current.read(current.current);
		if (Object.keys(wrong).length > 0) {
			setInTheWay(null);
			refuse(wrong, CORRECT_FIRST);
			return;
		}
		setErrors({});
		void save(input);
	}

	return {
		form,
		header,
		setHeader: (change) => setHeader((now) => ({ ...now, ...change })),
		errors,
		setErrors,
		setError,
		submit,
		pending,
		failure,
		inTheWay,
		guard,
	};
}
