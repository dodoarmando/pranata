import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ChevronDownIcon, PlusIcon } from "lucide-react";
import {
	type FormEvent,
	type KeyboardEvent,
	useCallback,
	useId,
	useMemo,
	useRef,
	useState,
} from "react";
import { flushSync } from "react-dom";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { errorMessage } from "@/admin/government/error-message";
import { FormBar, PageError, PageLoading, SaveButton } from "@/admin/page";
import {
	adoptIds,
	draftFromInput,
	emptyMember,
	type FieldErrors,
	type FormDraft,
	fillFromNik,
	inputFromDraft,
	isNumber,
	knownIds,
	MEMBERS_MAX,
	type MemberDraft,
	resized,
	sameFamily,
	typedNumber,
} from "@/admin/population/family-draft";
import { refreshPopulation } from "@/admin/population/forget";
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
	recordedAt,
} from "@/admin/population/member-grid";
import { PlacePicker, useHamletTerm } from "@/admin/population/place-picker";
import {
	cardQuery,
	nameQuery,
	nikQuery,
	useLookup,
} from "@/admin/population/use-lookup";
import { useStaleWrite } from "@/admin/stale-write";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError, errorCode } from "@/api/fetcher";
import type {
	FamilyInput,
	Place,
	PopulationLists,
} from "@/api/generated/model";
import {
	createFamily,
	updateFamily,
	useGetPopulationLists,
	useRevealFamily,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { messageFor } from "@/lib/errors";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";
import { toZonedInput } from "@/lib/village-time";

// A line that is up but carries nothing would otherwise keep "Menyimpan…" on
// screen for minutes.
const SAVE_TIMEOUT_MS = 30_000;

interface FormProps {
	// The RT the Family is in.
	rt: Place;
	// What the form starts with. It is read once: another Family needs another
	// `key`.
	initial: FormDraft;
	// `null` for a Family that is not saved yet.
	familyId: string | null;
	onSaved: (saved: { id: string; rt_id: string }) => void;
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

// A save that may have reached the API without its answer reaching us.
interface Attempt {
	// The rows it sent, in order.
	keys: string[];
	input: FamilyInput;
}

function Form({
	rt,
	initial,
	familyId,
	onSaved,
	lists,
}: Readonly<FormProps & { lists: PopulationLists }>) {
	const client = useQueryClient();
	const term = useHamletTerm();
	const today = toZonedInput(new Date().toISOString(), useTimeZone()).date;
	const extrasId = useId();
	const form = useRef<HTMLFormElement>(null);
	const [draft, setDraft] = useState(initial);
	// Moves on when the form holds what the server does, for the guard.
	const [version, setVersion] = useState(0);
	const [errors, setErrors] = useState<FieldErrors>({});
	// Why the last save failed, when that is no single field's fault.
	const [failure, setFailure] = useState<string | null>(null);
	const [pending, setPending] = useState(false);
	const [extrasOpen, setExtrasOpen] = useState(false);
	const attempts = useRef<Attempt[]>([]);
	const latest = useRef<FamilyInput | null>(null);
	const { look, found } = useLookup(draft.id);
	const options = useMemo(() => listOptions(lists), [lists]);
	const { members } = draft;

	const guard = useUnsavedGuard(
		{ ...draft, updated_at: null },
		String(version),
	);

	const send = useMutation({
		mutationFn: (input: FamilyInput) => {
			const signal = AbortSignal.timeout(SAVE_TIMEOUT_MS);
			return input.updated_at
				? updateFamily(input.id, input, { signal })
				: createFamily(input, { signal });
		},
		// Offline a save fails at once and says so. By default it would wait,
		// and be sent later behind the User's back.
		networkMode: "always",
		gcTime: 0,
	});
	const reveal = useRevealFamily({
		mutation: { networkMode: "always", gcTime: 0 },
	});

	async function readLatest(): Promise<FamilyInput & { updated_at: string }> {
		const stored = await reveal.mutateAsync({ id: draft.id });
		latest.current = stored;
		return { ...stored, updated_at: stored.updated_at ?? "" };
	}

	/**
	 * Saves `next`. A `stale_write` is settled here when it is the echo of a
	 * save of ours whose answer was lost: when the API already holds `next` it
	 * counts as saved, and when it holds what an earlier attempt sent, `next`
	 * goes on as an edit of that.
	 */
	async function store(next: FormDraft): Promise<void> {
		const { input } = inputFromDraft(next);
		try {
			await send.mutateAsync(input);
		} catch (error) {
			if (!(error instanceof ApiError) || error.status >= 500) {
				const keys = next.members.map((member) => member.key);
				attempts.current.push({ keys, input });
			}
			if (errorCode(error) !== "stale_write") throw error;
			const stored = await readLatest();
			if (sameFamily(stored, input)) return;
			const own = attempts.current.find((attempt) =>
				sameFamily(stored, attempt.input),
			);
			if (!own) throw error;
			// Used up, so a second refusal is somebody else's doing.
			attempts.current = [];
			const edit = {
				...next,
				updated_at: stored.updated_at,
				members: adoptIds(next.members, own.keys, stored.members),
			};
			setDraft(edit);
			await store(edit);
		}
	}

	async function save(next: FormDraft): Promise<void> {
		setPending(true);
		setFailure(null);
		try {
			await store(next);
		} catch (error) {
			if (errorCode(error) !== "stale_write") report(error);
			throw error;
		} finally {
			setPending(false);
		}
		setErrors({});
		refreshPopulation(client);
		onSaved({ id: next.id, rt_id: next.rt_id });
	}

	const stale = useStaleWrite({
		refetch: readLatest,
		resend: (token) => {
			const stored = latest.current?.members ?? [];
			return save({
				...draft,
				updated_at: token,
				members: knownIds(members, stored),
			});
		},
		discard: (stored) => {
			setDraft(draftFromInput(stored));
			setVersion((current) => current + 1);
			setErrors({});
			setFailure(null);
		},
	});

	// Shows what is wrong and puts the cursor on the first of it.
	function show(wrong: FieldErrors, failed: string | null) {
		const isExtra = (field: string) => /\.(reads|notes)$/.test(field);
		flushSync(() => {
			setPending(false);
			setErrors(wrong);
			setFailure(failed);
			if (Object.keys(wrong).some(isExtra)) setExtrasOpen(true);
		});
		const controls = [...(form.current?.elements ?? [])];
		const first = controls.find(
			(control) => (control.getAttribute("name") ?? "") in wrong,
		);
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
				form.current?.elements.namedItem(field) instanceof Element,
		);
		show(wrong, named ? CORRECT_FIRST : errorMessage(error));
	}

	function submit(event: FormEvent) {
		event.preventDefault();
		if (pending) return;
		const { errors: wrong } = inputFromDraft(draft);
		if (Object.keys(wrong).length > 0) {
			show(wrong, CORRECT_FIRST);
			return;
		}
		save(draft).catch(stale.onError);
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

	function setCount(count: number) {
		setDraft((all) => ({ ...all, members: resized(all.members, count) }));
	}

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

	const cardMatches = found(cardQuery(draft.card_number));
	const cardErrors = [
		...cardMatches.map((match) => `Sudah ${recordedAt(match, term)}`),
		// The Family that has it says more than that it is taken.
		...(errors.card_number &&
		!(errors.card_number === "card_number_taken" && cardMatches.length > 0)
			? [messageFor(errors.card_number)]
			: []),
	];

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
				<div className="flex flex-wrap items-start gap-3">
					<Field
						className="w-full @[36rem]:w-52"
						data-invalid={cardErrors.length > 0 || undefined}
					>
						<FieldLabel htmlFor="card_number">Nomor KK</FieldLabel>
						<Input
							id="card_number"
							name="card_number"
							autoFocus
							autoComplete="off"
							inputMode="numeric"
							className="tabular-nums"
							value={draft.card_number}
							aria-invalid={cardErrors.length > 0 || undefined}
							aria-describedby="card_number-pesan"
							onChange={(event) => {
								setDraft({ ...draft, card_number: event.target.value });
								setError("card_number", null);
							}}
							onBlur={() => {
								const number = typedNumber(draft.card_number);
								if (number !== draft.card_number) {
									setDraft({ ...draft, card_number: number });
								}
								if (number && !isNumber(number)) {
									setError("card_number", "card_number_format");
								}
								look(cardQuery(number));
							}}
						/>
						<div
							id="card_number-pesan"
							role="status"
							className="text-sm text-destructive empty:hidden"
						>
							{cardErrors.join(". ")}
						</div>
					</Field>
					<Field
						className="w-full flex-1 @[36rem]:min-w-60"
						data-invalid={errors.address ? true : undefined}
					>
						<FieldLabel htmlFor="address">Alamat (jalan atau rumah)</FieldLabel>
						<Input
							id="address"
							name="address"
							autoComplete="off"
							spellCheck={false}
							value={draft.address}
							aria-invalid={errors.address ? true : undefined}
							aria-describedby={errors.address ? "address-pesan" : undefined}
							onChange={(event) => {
								setDraft({ ...draft, address: event.target.value });
								setError("address", null);
							}}
						/>
						{errors.address ? (
							<FieldError id="address-pesan">
								{messageFor(errors.address)}
							</FieldError>
						) : null}
					</Field>
					<CountField count={members.length} onChange={setCount} />
					{familyId ? (
						<Field
							className="w-full @[36rem]:w-48"
							data-invalid={errors.rt_id ? true : undefined}
						>
							<FieldLabel htmlFor="rt_id">RT</FieldLabel>
							<PlacePicker
								id="rt_id"
								name="rt_id"
								current={rt}
								value={draft.rt_id}
								aria-invalid={errors.rt_id ? true : undefined}
								onChange={(rtId) => {
									setDraft({ ...draft, rt_id: rtId });
									setError("rt_id", null);
								}}
							/>
							{errors.rt_id ? (
								<FieldError>{messageFor(errors.rt_id)}</FieldError>
							) : null}
						</Field>
					) : null}
				</div>

				<section aria-label="Anggota keluarga">
					<div className="rounded-xl border bg-card">
						<GridHead className={PERSON_COLUMNS} columns={PERSON_HEADS} />
						<ol>
							{members.map((member, index) => (
								<PersonRow key={member.key} {...row(member, index)} />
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
								<FamilyRow key={member.key} {...row(member, index)} />
							))}
						</ol>
					</div>
				</section>
			</div>

			<FormBar className="mt-0 mb-0 md:mb-0">
				<SaveButton pending={pending}>
					{familyId ? "Simpan" : "Simpan, lanjut KK berikutnya"}
				</SaveButton>
				<Button
					type="button"
					variant="outline"
					disabled={pending || members.length >= MEMBERS_MAX}
					onClick={add}
				>
					<PlusIcon data-icon="inline-start" />
					Tambah anggota
				</Button>
				{failure ? (
					<p role="alert" className="text-sm/relaxed text-destructive">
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
							<ExtraRow key={member.key} {...row(member, index)} />
						))}
					</ol>
				</div>
			</details>

			<RemoveDialog
				name={removing === null ? null : nameOf(members[removing], removing)}
				saved={removing !== null && Boolean(members[removing]?.id)}
				onCancel={() => setRemoving(null)}
				onRemove={() => removing !== null && remove(removing)}
			/>
			{guard}
			{stale.dialog}
		</form>
	);
}

const CORRECT_FIRST = "Belum tersimpan. Perbaiki dulu isian yang ditandai.";

// Asked for an empty row too: a wrong press must not cost a typed one.
function RemoveDialog({
	name,
	saved,
	onCancel,
	onRemove,
}: Readonly<{
	name: string | null;
	// Whether the member is recorded already, and not only typed.
	saved: boolean;
	onCancel: () => void;
	onRemove: () => void;
}>) {
	return (
		<Dialog open={name !== null} onOpenChange={(open) => !open && onCancel()}>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Hapus {name}?</DialogTitle>
					<DialogDescription>
						{saved
							? "Orang ini dihapus dari data penduduk saat keluarga disimpan."
							: "Isian di baris ini hilang."}
					</DialogDescription>
				</DialogHeader>
				<DialogFooter>
					<Button type="button" variant="outline" onClick={onCancel}>
						Batal
					</Button>
					<Button type="button" variant="destructive" onClick={onRemove}>
						Hapus
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}

// "Jumlah anggota" as staff read it off the card. While it is being typed it
// shows what is typed; after that, how many rows there are.
function CountField({
	count,
	onChange,
}: Readonly<{ count: number; onChange: (count: number) => void }>) {
	const [typed, setTyped] = useState<string | null>(null);
	return (
		<Field className="w-full @[36rem]:w-36">
			<FieldLabel htmlFor="member_count">Jumlah anggota</FieldLabel>
			<Input
				id="member_count"
				autoComplete="off"
				inputMode="numeric"
				className="@[36rem]:w-20"
				value={typed ?? String(count)}
				onClick={(event) => event.currentTarget.select()}
				onChange={(event) => {
					const text = event.target.value.replace(/\D/g, "").slice(0, 2);
					setTyped(text);
					if (text) onChange(Number(text));
				}}
				onBlur={() => setTyped(null)}
			/>
		</Field>
	);
}
