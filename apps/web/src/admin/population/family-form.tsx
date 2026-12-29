import { Link } from "@tanstack/react-router";
import {
	type FormEvent,
	useCallback,
	useEffect,
	useRef,
	useState,
} from "react";
import { flushSync } from "react-dom";
import { errorMessage } from "@/admin/government/error-message";
import { FormBar, SaveButton } from "@/admin/page";
import { CardFields } from "@/admin/population/card-fields";
import {
	type FieldErrors,
	type FormDraft,
	inputFromDraft,
	MEMBERS_MAX,
	type MemberDraft,
} from "@/admin/population/family-draft";
import { WithLists } from "@/admin/population/lists";
import {
	AddMember,
	isExtraError,
	useMemberTables,
} from "@/admin/population/member-tables";
import {
	type SavedFamily,
	useFamilySave,
} from "@/admin/population/use-family-save";
import {
	CORRECT_FIRST,
	fieldErrorsOf,
	useFormErrors,
} from "@/admin/population/use-form-errors";
import {
	cardQuery,
	nameQuery,
	nikQuery,
	useLookup,
} from "@/admin/population/use-lookup";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError } from "@/api/fetcher";
import type {
	Place,
	PopulationLists,
	ResidentState,
} from "@/api/generated/model";
import { messageFor } from "@/lib/errors";

interface FormProps {
	// The RT the Family is in.
	rt: Place;
	// Once the first data is locked, what became of everyone in the Family, by
	// their id: people then only come and go by events, and the RT changes by a
	// move (D-73, D-80).
	locked?: Readonly<Record<string, ResidentState>>;
	// What the form starts with. It is read once: another Family needs another
	// `key`.
	initial: FormDraft;
	// `null` for a Family that is not saved yet.
	familyId: string | null;
	// `initial` comes from a file and nobody has looked at it: the form says from
	// the start what is wrong with it and who is recorded already.
	unread?: boolean;
	onSaved: (saved: SavedFamily) => void;
}

/** One Family as it stands on its family card, typed or corrected (D-76). */
export function FamilyForm(props: Readonly<FormProps>) {
	return <WithLists>{(lists) => <Form {...props} lists={lists} />}</WithLists>;
}

function Form({
	rt,
	locked,
	initial,
	familyId,
	unread = false,
	onSaved,
	lists,
}: Readonly<FormProps & { lists: PopulationLists }>) {
	const [draft, setDraft] = useState(initial);
	// What stands in the form now, for `submit`.
	const current = useRef(draft);
	current.current = draft;
	// Moves on when the form holds what the server does, for the guard.
	const [version, setVersion] = useState(0);
	const { form, errors, setErrors, setError, ...shown } = useFormErrors(() =>
		unread ? inputFromDraft(initial).errors : {},
	);
	const lookup = useLookup(draft.id);
	const { look } = lookup;
	const { members } = draft;
	useEffect(() => {
		if (!unread) return;
		look(cardQuery(initial.card_number));
		for (const member of initial.members) {
			look(nikQuery(member));
			look(nameQuery(member));
		}
	}, [unread, initial, look]);

	const setMembers = useCallback(
		(update: (members: MemberDraft[]) => MemberDraft[]) =>
			setDraft((all) => ({ ...all, members: update(all.members) })),
		[],
	);
	const people = useMemberTables({
		form,
		members,
		setMembers,
		errors,
		setErrors,
		setError,
		lookup,
		lists,
		mayRemove: () => !locked,
		states: locked,
	});

	const guard = useUnsavedGuard(
		{ ...draft, updated_at: null },
		String(version),
	);

	const { save, pending, dialog, failure, setFailure } = useFamilySave({
		draft,
		setDraft,
		onSaved: (saved) => {
			setVersion((current) => current + 1);
			onSaved(saved);
		},
		onRefused: report,
		onLoaded: () => {
			setVersion((current) => current + 1);
			setErrors({});
		},
	});

	function show(wrong: FieldErrors, failed: string | null) {
		shown.show(wrong, () => {
			setFailure(failed);
			if (Object.keys(wrong).some(isExtraError)) people.openExtras();
		});
	}

	function report(error: unknown) {
		if (!(error instanceof ApiError)) {
			show({}, messageFor("connection_lost"));
			return;
		}
		const wrong = fieldErrorsOf(error);
		// Somebody recorded it since the User left the field: say who has it.
		if (wrong.card_number === "card_number_taken") {
			look(cardQuery(draft.card_number), true);
		}
		members.forEach((member, index) => {
			if (wrong[`members.${index}.nik`] === "nik_taken") {
				look(nikQuery(member), true);
			}
		});
		show(wrong, shown.hasField(wrong) ? CORRECT_FIRST : errorMessage(error));
	}

	function submit(event: FormEvent) {
		event.preventDefault();
		if (pending) return;
		// The press did not take the focus (see the bar below), so the last
		// field is left only now, and what it says is read before the save.
		const { submitter } = event.nativeEvent as SubmitEvent;
		flushSync(() => submitter?.focus());
		const { errors: wrong } = inputFromDraft(current.current);
		if (Object.keys(wrong).length > 0) {
			show(wrong, CORRECT_FIRST);
			return;
		}
		setErrors({});
		save(current.current);
	}

	return (
		<form
			ref={form}
			noValidate
			autoComplete="off"
			onSubmit={submit}
			onKeyDown={people.onKeyDown}
			className="@container flex flex-1 flex-col gap-5"
		>
			{locked ? (
				<p className="max-w-prose text-sm/relaxed">
					Halaman ini untuk mengoreksi data yang keliru. Setelah data awal
					dikunci, anggota bertambah atau berkurang lewat peristiwa, dan RT
					diganti lewat pindah RT. Catat keduanya dari{" "}
					<Link
						to="/admin/kependudukan/keluarga/$id"
						params={{ id: draft.id }}
						className="font-medium underline underline-offset-4"
					>
						halaman keluarga
					</Link>
					.
				</p>
			) : null}
			{/* What is typed while it is being saved would be lost. */}
			<div inert={pending} className="grid gap-5">
				<CardFields
					draft={draft}
					setDraft={setDraft}
					rt={familyId && !locked ? { current: rt } : null}
					counted={!locked}
					errors={errors}
					setError={setError}
					lookup={lookup}
				/>
				{people.tables}
			</div>

			<FormBar
				className="mt-0 mb-0 md:mb-0"
				// Leaving a field can put a line under it or take one away. With
				// that the bar would move under the mouse between press and
				// release, and the click would be lost.
				onMouseDown={(event) => event.preventDefault()}
			>
				<SaveButton pending={pending}>
					{familyId || unread ? "Simpan" : "Simpan, lanjut KK berikutnya"}
				</SaveButton>
				{locked ? null : (
					<AddMember
						disabled={pending || members.length >= MEMBERS_MAX}
						onClick={people.add}
					/>
				)}
				{failure ? (
					<p
						role="alert"
						className="text-sm/relaxed text-destructive max-sm:order-first max-sm:w-full"
					>
						{failure}
					</p>
				) : null}
			</FormBar>

			<div inert={pending}>{people.extras}</div>

			{people.dialog}
			{guard}
			{dialog}
		</form>
	);
}
