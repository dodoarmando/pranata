import { type FormEvent, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { errorMessage } from "@/admin/government/error-message";
import { FormBar, FormSection, SaveButton } from "@/admin/page";
import {
	ListField,
	NoteField,
	TextField,
} from "@/admin/population/change-fields";
import { useToday } from "@/admin/population/facts";
import type { FieldErrors } from "@/admin/population/family-draft";
import { WithLists } from "@/admin/population/lists";
import {
	draftFromStay,
	inputFromStay,
	type StayDraft,
	sameStay,
	stayErrors,
	stayInputOf,
} from "@/admin/population/stay-draft";
import { useDraftSave } from "@/admin/population/use-draft-save";
import {
	CORRECT_FIRST,
	enterGoesOn,
	fieldErrorsOf,
	useFormErrors,
} from "@/admin/population/use-form-errors";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError } from "@/api/fetcher";
import type { PopulationLists, StayInput } from "@/api/generated/model";
import {
	createStay,
	getStay,
	revealStay,
	updateStay,
} from "@/api/generated/population/population";
import { messageFor } from "@/lib/errors";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

/**
 * A stay as its form holds it. The form saves the whole of it, so it is not
 * read without its number (D-68), and the older answer comes first: a change
 * between the two is then noticed by its token.
 */
export async function readStay(
	id: string,
	options: { signal: AbortSignal },
): Promise<StayInput> {
	const stay = await getStay(id, options);
	const { identity_number } = await revealStay(id, options);
	return stayInputOf(stay, identity_number ?? null);
}

interface FormProps {
	/** What the form starts with. It is read once. */
	initial: StayDraft;
	/** The form is held; nobody has left it. */
	onSaved: (id: string) => void;
}

/** Records or corrects one Temporary Stay (D-83). */
export function StayForm(props: Readonly<FormProps>) {
	return <WithLists>{(lists) => <Form {...props} lists={lists} />}</WithLists>;
}

function Form({
	initial,
	onSaved,
	lists,
}: Readonly<FormProps & { lists: PopulationLists }>) {
	const today = useToday();
	const [draft, setDraft] = useState(initial);
	// What stands in the form now, for `submit`.
	const current = useRef(draft);
	current.current = draft;
	// Moves on when the form holds what the server does, for the guard.
	const [version, setVersion] = useState(0);
	const { form, errors, setErrors, setError, ...shown } = useFormErrors();
	const { updated_at: _, ...typed } = draft;
	const guard = useUnsavedGuard(typed, String(version));
	const { save, pending, dialog, failure, setFailure } = useDraftSave({
		draft,
		setDraft,
		inputOf: inputFromStay,
		draftOf: draftFromStay,
		same: sameStay,
		send: (input: StayInput, request) =>
			input.updated_at
				? updateStay(input.id, input, request)
				: createStay(input, request),
		readStored: readStay,
		done: "Penduduk sementara tersimpan.",
		onSaved: ({ id }) => {
			setVersion((now) => now + 1);
			onSaved(id);
		},
		onRefused: report,
		onLoaded: () => {
			setVersion((now) => now + 1);
			setErrors({});
		},
	});

	const show = (wrong: FieldErrors, failed: string) =>
		shown.show(wrong, () => setFailure(failed));

	function report(error: unknown) {
		if (!(error instanceof ApiError)) {
			show({}, messageFor("connection_lost"));
			return;
		}
		const wrong = fieldErrorsOf(error);
		show(wrong, shown.hasField(wrong) ? CORRECT_FIRST : errorMessage(error));
	}

	function submit(event: FormEvent) {
		event.preventDefault();
		if (pending) return;
		// The press did not take the focus (see the bar below), so the last field
		// is left only now.
		const { submitter } = event.nativeEvent as SubmitEvent;
		flushSync(() => submitter?.focus());
		const wrong = stayErrors(current.current, today);
		if (Object.keys(wrong).length > 0) {
			show(wrong, CORRECT_FIRST);
			return;
		}
		setErrors({});
		save(current.current);
	}

	/** What every field of the form needs. */
	const field = (name: keyof StayDraft) => ({
		name,
		error: errors[name],
		value: draft[name] ?? "",
		onChange: (text: string) => {
			setDraft((all) => ({ ...all, [name]: text }));
			setError(name, null);
		},
	});
	const date = (name: "birth_date" | "arrived_on" | "left_on") => ({
		...field(name),
		inputMode: "numeric" as const,
		placeholder: "hh-bb-tttt",
		className: "tabular-nums sm:w-40",
		onBlur: () => {
			const day = parseTypedDate(draft[name]);
			if (day) setDraft((all) => ({ ...all, [name]: formatTypedDate(day) }));
		},
	});

	return (
		<form
			ref={form}
			noValidate
			autoComplete="off"
			onSubmit={submit}
			onKeyDown={enterGoesOn}
			className="flex flex-1 flex-col gap-5"
		>
			{/* What is typed while it is being saved would be lost. */}
			<div inert={pending} className="grid gap-5">
				<FormSection
					title="Orangnya"
					description="Isi menurut kartu yang ditunjukkan."
				>
					<TextField {...field("name")} label="Nama lengkap" maxLength={100} />
					<ListField
						{...field("sex")}
						label="Jenis kelamin"
						none="Pilih"
						options={lists.sex}
					/>
					<TextField
						{...field("identity_number")}
						label="Nomor identitas"
						help="NIK, nomor paspor, atau kartu lain. Kosongkan kalau tidak ada."
						maxLength={40}
						className="tabular-nums"
					/>
					<TextField
						{...field("birth_place")}
						label="Tempat lahir"
						maxLength={100}
					/>
					<div className="grid gap-4 sm:grid-cols-2">
						<TextField
							{...date("birth_date")}
							label="Tanggal lahir"
							help={
								errors.birth_date === "birth_date_or_age"
									? undefined
									: "Kalau tidak diketahui, isi umurnya saja."
							}
						/>
						<TextField
							{...field("age")}
							label="Umur (tahun)"
							inputMode="numeric"
							maxLength={3}
							className="tabular-nums sm:w-24"
						/>
					</div>
					<TextField
						{...field("occupation")}
						label="Pekerjaan"
						maxLength={100}
					/>
					<ListField
						{...field("nationality")}
						label="Kewarganegaraan"
						options={lists.citizenship}
					/>
					{draft.nationality === "wna" ? (
						<TextField
							{...field("country_of_origin")}
							label="Negara asal"
							maxLength={100}
						/>
					) : null}
				</FormSection>
				<FormSection title="Kedatangannya">
					<TextField {...date("arrived_on")} label="Tanggal datang" />
					<TextField
						{...date("left_on")}
						label="Tanggal pergi"
						help="Kosongkan selama orangnya masih di sini."
					/>
					<TextField {...field("from")} label="Datang dari" maxLength={200} />
					<TextField
						{...field("purpose")}
						label="Maksud kedatangan"
						maxLength={200}
					/>
				</FormSection>
				<FormSection
					title="Tempat tinggalnya di desa"
					description="Orang yang didatangi atau pemilik rumahnya."
				>
					<TextField
						{...field("host_name")}
						label="Nama pemilik rumah"
						maxLength={100}
					/>
					<TextField
						{...field("host_address")}
						label="Alamat rumah"
						maxLength={200}
					/>
					<NoteField
						{...field("notes")}
						label="Catatan"
						help="Ikut tercetak di buku. Jangan tulis NIK, nomor KK, atau nomor paspor di sini."
					/>
				</FormSection>
			</div>
			<FormBar
				// Leaving a field can put a line under it or take one away. With that
				// the bar would move under the mouse between press and release, and
				// the click would be lost.
				onMouseDown={(event) => event.preventDefault()}
			>
				<SaveButton pending={pending} />
				{failure ? (
					<p
						role="alert"
						className="text-sm/relaxed text-destructive max-sm:order-first max-sm:w-full"
					>
						{failure}
					</p>
				) : null}
			</FormBar>
			{guard}
			{dialog}
		</form>
	);
}
