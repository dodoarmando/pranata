import { ChevronDownIcon, PlusIcon } from "lucide-react";
import {
	type FormEvent,
	type KeyboardEvent,
	useCallback,
	useEffect,
	useId,
	useMemo,
	useRef,
	useState,
} from "react";
import { flushSync } from "react-dom";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { errorMessage } from "@/admin/government/error-message";
import { FormBar, PageError, PageLoading, SaveButton } from "@/admin/page";
import { CardFields } from "@/admin/population/card-fields";
import {
	emptyMember,
	type FieldErrors,
	type FormDraft,
	fillFromNik,
	inputFromDraft,
	isNumber,
	MEMBERS_MAX,
	type MemberDraft,
	typedNumber,
} from "@/admin/population/family-draft";
import {
	EXTRA_COLUMNS,
	EXTRA_HEADS,
	ExtraRow,
	FAMILY_COLUMNS,
	FAMILY_HEADS,
	FamilyRow,
	GridHead,
	listOptions,
	nameOf,
	PERSON_COLUMNS,
	PERSON_HEADS,
	PersonRow,
	type RowProps,
} from "@/admin/population/member-grid";
import { useHamletTerm } from "@/admin/population/place-picker";
import { openRecorded } from "@/admin/population/recorded-family";
import {
	RemoveDialog,
	type RemoveEffect,
} from "@/admin/population/remove-dialog";
import {
	type SavedFamily,
	useFamilySave,
} from "@/admin/population/use-family-save";
import {
	cardQuery,
	nameQuery,
	nikQuery,
	useLookup,
} from "@/admin/population/use-lookup";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError } from "@/api/fetcher";
import type { Place, PopulationLists } from "@/api/generated/model";
import { useGetPopulationLists } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { messageFor } from "@/lib/errors";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";
import { toZonedInput } from "@/lib/village-time";

interface FormProps {
	// The RT the Family is in.
	rt: Place;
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
	const lists = useGetPopulationLists({
		query: { staleTime: Number.POSITIVE_INFINITY },
	});
	if (lists.data) return <Form {...props} lists={lists.data} />;
	return lists.isError ? (
		<PageError>{errorMessage(lists.error)}</PageError>
	) : (
		<PageLoading />
	);
}

function Form({
	rt,
	initial,
	familyId,
	unread = false,
	onSaved,
	lists,
}: Readonly<FormProps & { lists: PopulationLists }>) {
	const term = useHamletTerm();
	const today = toZonedInput(new Date().toISOString(), useTimeZone()).date;
	const extrasId = useId();
	const form = useRef<HTMLFormElement>(null);
	const [draft, setDraft] = useState(initial);
	// What stands in the form now, for `submit`.
	const current = useRef(draft);
	current.current = draft;
	// Moves on when the form holds what the server does, for the guard.
	const [version, setVersion] = useState(0);
	const [errors, setErrors] = useState<FieldErrors>(() =>
		unread ? inputFromDraft(initial).errors : {},
	);
	const [extrasOpen, setExtrasOpen] = useState(false);
	const lookup = useLookup(draft.id);
	const { look, found } = lookup;
	const options = useMemo(() => listOptions(lists), [lists]);
	const { members } = draft;
	useEffect(() => {
		if (!unread) return;
		look(cardQuery(initial.card_number));
		for (const member of initial.members) {
			look(nikQuery(member));
			look(nameQuery(member));
		}
	}, [unread, initial, look]);

	const guard = useUnsavedGuard(
		{ ...draft, updated_at: null },
		String(version),
	);

	const { save, pending, dialog, failure, setFailure } = useFamilySave({
		draft,
		setDraft,
		onSaved,
		onRefused: report,
		onLoaded: () => {
			setVersion((current) => current + 1);
			setErrors({});
		},
	});

	// Shows what is wrong and puts the cursor on the first of it.
	function show(wrong: FieldErrors, failed: string | null) {
		const isExtra = (field: string) => /\.(reads|notes)$/.test(field);
		flushSync(() => {
			setErrors(wrong);
			setFailure(failed);
			if (Object.keys(wrong).some(isExtra)) setExtrasOpen(true);
		});
		const controls = [...(form.current?.elements ?? [])];
		// A person of another Family is told apart by their name.
		const first = controls.find((control) => {
			const name = control.getAttribute("name") ?? "";
			return name in wrong || name.replace(/\.name$/, ".id") in wrong;
		});
		// Who is the head is asked in every row; the first one will do.
		const target =
			first ??
			("members" in wrong
				? form.current?.elements.namedItem("members.0.relationship")
				: controls.find((control) => control.matches("[type=submit]")));
		if (target instanceof HTMLElement) target.focus();
	}

	function report(error: unknown) {
		if (!(error instanceof ApiError)) {
			show({}, messageFor("connection_lost"));
			return;
		}
		const wrong: Record<string, string> = {};
		for (const { field, code } of error.problem?.errors ?? []) {
			wrong[field] ??= code;
		}
		// Somebody recorded it since the User left the field: say who has it.
		if (wrong.card_number === "card_number_taken") {
			look(cardQuery(draft.card_number), true);
		}
		members.forEach((member, index) => {
			if (wrong[`members.${index}.nik`] === "nik_taken") {
				look(nikQuery(member), true);
			}
		});
		const named = Object.keys(wrong).some(
			(field) =>
				field === "members" ||
				/^members\.\d+\.id$/.test(field) ||
				form.current?.elements.namedItem(field) instanceof Element,
		);
		show(wrong, named ? CORRECT_FIRST : errorMessage(error));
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

	// Enter goes on to the next field, as in a spreadsheet. A browser would
	// save the form from any field, with half a Family in it.
	function onKeyDown(event: KeyboardEvent<HTMLFormElement>) {
		const { target } = event;
		if (event.altKey && event.key === "Delete" && target instanceof Element) {
			const at = /^members\.(\d+)\./.exec(target.getAttribute("name") ?? "");
			if (at && removable) askToRemove(Number(at[1]));
			return;
		}
		if (event.altKey && event.key === "Enter" && target instanceof Element) {
			event.preventDefault();
			openRecorded(event.currentTarget, target.getAttribute("name") ?? "");
			return;
		}
		if (
			event.key !== "Enter" ||
			!(
				target instanceof HTMLInputElement ||
				target instanceof HTMLSelectElement
			)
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

	const focusField = (name: string) => {
		const control = form.current?.elements.namedItem(name);
		if (control instanceof HTMLElement) control.focus();
	};

	const setError = useCallback((field: string, code: string | null) => {
		setErrors((all) => {
			if ((all[field] ?? null) === code) return all;
			const { [field]: _, ...others } = all;
			return code ? { ...others, [field]: code } : others;
		});
	}, []);

	const change = useCallback(
		(index: number, fields: Partial<MemberDraft>) => {
			setDraft((all) => ({
				...all,
				members: all.members.map((member, at) =>
					at === index ? { ...member, ...fields } : member,
				),
			}));
			for (const field of Object.keys(fields)) {
				setError(`members.${index}.${field}`, null);
				if (field === "relationship") setError("members", null);
			}
		},
		[setError],
	);

	// Reads what stands in a field once the User has left it.
	const leave = useCallback<RowProps["onLeave"]>(
		(index, field, member) => {
			if (field === "nik" && member.nik.trim()) {
				const read = fillFromNik(
					{ ...member, nik: typedNumber(member.nik) },
					today,
				);
				const { nik, birth_date, sex, from_nik } = read;
				const same = (["nik", "birth_date", "sex"] as const).every(
					(at) => read[at] === member[at],
				);
				if (!same) change(index, { nik, birth_date, sex, from_nik });
				if (!isNumber(nik)) setError(`members.${index}.nik`, "nik_format");
				look(nikQuery(read));
				look(nameQuery(read));
			}
			if (field === "birth_date" && member.birth_date.trim()) {
				const day = parseTypedDate(member.birth_date);
				if (!day) {
					setError(`members.${index}.birth_date`, "birth_date_unreadable");
				} else if (formatTypedDate(day) !== member.birth_date) {
					change(index, { birth_date: formatTypedDate(day) });
				}
				look(nameQuery(member));
			}
			if (field === "name") look(nameQuery(member));
		},
		[today, change, setError, look],
	);

	function add() {
		flushSync(() =>
			setDraft((all) => ({
				...all,
				members: [...all.members, emptyMember()],
			})),
		);
		focusField(`members.${members.length}.name`);
	}

	const removable = members.length > 1;
	const [removing, setRemoving] = useState<number | null>(null);
	const askToRemove = useCallback((index: number) => setRemoving(index), []);

	function remove(index: number) {
		setRemoving(null);
		setDraft({ ...draft, members: members.filter((_, at) => at !== index) });
		// The rows below move up, and their errors would stay behind.
		setErrors(
			Object.fromEntries(
				Object.entries(errors).filter(
					([field]) => !field.startsWith("members."),
				),
			),
		);
	}

	function effectOf(index: number): RemoveEffect {
		if (errors[`members.${index}.id`]) return "elsewhere";
		const member = members[index];
		if (member?.recorded) return "recorded";
		return member && found(nikQuery(member)).length > 0 ? "elsewhere" : "typed";
	}

	const row = (member: MemberDraft, index: number): RowProps => ({
		member,
		index,
		options,
		errors,
		found,
		term,
		onChange: change,
		onLeave: leave,
		onRemove: removable ? askToRemove : undefined,
	});

	return (
		<form
			ref={form}
			noValidate
			autoComplete="off"
			onSubmit={submit}
			onKeyDown={onKeyDown}
			className="@container flex flex-1 flex-col gap-5"
		>
			{/* What is typed while it is being saved would be lost. */}
			<div inert={pending} className="grid gap-5">
				<CardFields
					draft={draft}
					setDraft={setDraft}
					rt={familyId ? rt : null}
					errors={errors}
					setError={setError}
					lookup={lookup}
				/>

				<section aria-label="Anggota keluarga">
					<div className="rounded-xl border bg-card">
						<GridHead className={PERSON_COLUMNS} columns={PERSON_HEADS} />
						<ol>
							{members.map((member, index) => (
								<PersonRow key={member.id} {...row(member, index)} />
							))}
						</ol>
					</div>
				</section>

				<section aria-label="Status dan orang tua" className="grid gap-2">
					{errors.members ? (
						<p role="alert" className="text-sm text-destructive">
							{messageFor(errors.members)}
						</p>
					) : null}
					<div className="rounded-xl border bg-card">
						<GridHead className={FAMILY_COLUMNS} columns={FAMILY_HEADS} />
						<ol>
							{members.map((member, index) => (
								<FamilyRow key={member.id} {...row(member, index)} />
							))}
						</ol>
					</div>
				</section>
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
				<Button
					type="button"
					variant="outline"
					className="max-sm:w-9 max-sm:px-0 max-sm:has-data-[icon=inline-start]:pl-0"
					disabled={pending || members.length >= MEMBERS_MAX}
					onClick={add}
				>
					<PlusIcon data-icon="inline-start" />
					<span className="max-sm:sr-only">Tambah anggota</span>
				</Button>
				{failure ? (
					<p
						role="alert"
						className="text-sm/relaxed text-destructive max-sm:order-first max-sm:w-full"
					>
						{failure}
					</p>
				) : null}
			</FormBar>

			<details
				open={extrasOpen}
				onToggle={(event) => setExtrasOpen(event.currentTarget.open)}
				className="group"
				inert={pending}
			>
				<summary
					id={extrasId}
					className="flex w-fit cursor-pointer list-none items-center gap-2 rounded-md text-sm font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring/50 [&::-webkit-details-marker]:hidden"
				>
					<ChevronDownIcon
						aria-hidden="true"
						className="size-4 text-muted-foreground transition-transform group-open:rotate-180"
					/>
					Dapat membaca dan keterangan
				</summary>
				<div className="mt-3 rounded-xl border bg-card">
					<GridHead className={EXTRA_COLUMNS} columns={EXTRA_HEADS} />
					<ol aria-labelledby={extrasId}>
						{members.map((member, index) => (
							<ExtraRow key={member.id} {...row(member, index)} />
						))}
					</ol>
				</div>
			</details>

			<RemoveDialog
				name={removing === null ? null : nameOf(members[removing], removing)}
				effect={removing === null ? "typed" : effectOf(removing)}
				onCancel={() => setRemoving(null)}
				onRemove={() => removing !== null && remove(removing)}
			/>
			{guard}
			{dialog}
		</form>
	);
}

const CORRECT_FIRST = "Belum tersimpan. Perbaiki dulu isian yang ditandai.";
