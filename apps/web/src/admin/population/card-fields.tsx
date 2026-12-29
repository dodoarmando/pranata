import {
	type Dispatch,
	type ReactNode,
	type SetStateAction,
	useState,
} from "react";
import {
	type FieldErrors,
	type FormDraft,
	isNumber,
	resized,
	typedNumber,
} from "@/admin/population/family-draft";
import { PlacePicker, useHamletTerm } from "@/admin/population/place-picker";
import { RecordedLink, recordedAt } from "@/admin/population/recorded-family";
import { cardQuery, type Lookup } from "@/admin/population/use-lookup";
import type { LookupMatch, Place } from "@/api/generated/model";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { messageFor } from "@/lib/errors";

/** The first line of the form: what the family card says above its tables. */
export function CardFields({
	draft,
	setDraft,
	rt,
	counted = true,
	ofEmptied,
	errors,
	setError,
	lookup,
}: Readonly<{
	draft: FormDraft;
	setDraft: Dispatch<SetStateAction<FormDraft>>;
	// The RT can be chosen, with the one a recorded Family is in. `null` where it
	// stays as it is.
	rt: { current?: Place } | null;
	// Whether "Jumlah anggota" adds and removes rows.
	counted?: boolean;
	// What to say of a Family that has the number though nobody lives in it any
	// more, after the lock. Such a form starts with other fields.
	ofEmptied?: (match: LookupMatch) => ReactNode;
	errors: FieldErrors;
	setError: (field: string, code: string | null) => void;
	lookup: Lookup;
}>) {
	const term = useHamletTerm();
	const all = lookup.found(cardQuery(draft.card_number));
	// After the lock every Family that somebody lives in has a head.
	const emptied = ofEmptied
		? all.filter(({ family }) => !family.head_name)
		: [];
	const matches = all.filter((match) => !emptied.includes(match));
	// The Family that has the number says more than that it is taken.
	const code =
		errors.card_number === "card_number_taken" && matches.length > 0
			? undefined
			: errors.card_number;
	const wrong = matches.length > 0 || Boolean(code) || undefined;

	function set(field: "card_number" | "address" | "rt_id", text: string) {
		setDraft((all) => ({ ...all, [field]: text }));
		setError(field, null);
	}

	return (
		<div className="flex flex-wrap items-start gap-3">
			<Field
				className="w-full @[36rem]:w-52"
				data-invalid={wrong}
				data-recorded-scope="card_number"
			>
				<FieldLabel htmlFor="card_number">Nomor KK</FieldLabel>
				<Input
					id="card_number"
					name="card_number"
					autoFocus={!ofEmptied}
					autoComplete="off"
					inputMode="numeric"
					className="tabular-nums"
					value={draft.card_number}
					aria-invalid={wrong}
					aria-describedby="card_number-pesan"
					onChange={(event) => set("card_number", event.target.value)}
					onBlur={() => {
						const number = typedNumber(draft.card_number);
						if (number !== draft.card_number) set("card_number", number);
						if (number && !isNumber(number)) {
							setError("card_number", "card_number_format");
						}
						lookup.look(cardQuery(number));
					}}
				/>
				<div
					id="card_number-pesan"
					role="status"
					className="text-sm text-destructive empty:hidden"
				>
					{matches.map((match) => (
						<p key={match.family.id}>
							Sudah {recordedAt(match, term)}. <RecordedLink match={match} />
						</p>
					))}
					{emptied.map((match) => (
						<p key={match.family.id} className="text-muted-foreground">
							Nomor KK ini milik keluarga yang sudah kosong.{" "}
							{ofEmptied?.(match)}
						</p>
					))}
					{code ? <p>{messageFor(code)}</p> : null}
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
					onChange={(event) => set("address", event.target.value)}
				/>
				{errors.address ? (
					<FieldError id="address-pesan">
						{messageFor(errors.address)}
					</FieldError>
				) : null}
			</Field>
			{counted ? (
				<CountField
					count={draft.members.length}
					onChange={(count) =>
						setDraft((all) => ({
							...all,
							members: resized(all.members, count),
						}))
					}
				/>
			) : null}
			{rt ? (
				<Field
					className="w-full @[36rem]:w-48"
					data-invalid={errors.rt_id ? true : undefined}
				>
					<FieldLabel htmlFor="rt_id">RT</FieldLabel>
					<PlacePicker
						id="rt_id"
						name="rt_id"
						current={rt.current}
						placeholder={rt.current ? undefined : "Pilih RT"}
						value={draft.rt_id}
						aria-invalid={errors.rt_id ? true : undefined}
						onChange={(rtId) => set("rt_id", rtId)}
					/>
					{errors.rt_id ? (
						<FieldError>{messageFor(errors.rt_id)}</FieldError>
					) : null}
				</Field>
			) : null}
		</div>
	);
}

// "Jumlah anggota" as staff read it off the card. While it is being typed it
// shows what is typed; after that, how many rows there are.
function CountField({
	count,
	onChange,
}: Readonly<{ count: number; onChange: (count: number) => void }>) {
	const [typed, setTyped] = useState<string | null>(null);
	// Fewer were asked for than there are rows that hold something.
	const [kept, setKept] = useState(false);
	return (
		<Field className="w-full @[36rem]:w-36">
			<FieldLabel htmlFor="member_count">Jumlah anggota</FieldLabel>
			<Input
				id="member_count"
				autoComplete="off"
				inputMode="numeric"
				className="@[36rem]:w-20"
				value={typed ?? String(count)}
				aria-describedby="member_count-pesan"
				onClick={(event) => event.currentTarget.select()}
				onChange={(event) => {
					const text = event.target.value.replace(/\D/g, "").slice(0, 2);
					setTyped(text);
					setKept(false);
					if (text) onChange(Number(text));
				}}
				onBlur={() => {
					if (typed) setKept(Math.max(Number(typed), 1) < count);
					setTyped(null);
				}}
			/>
			<p
				id="member_count-pesan"
				role="status"
				className="text-sm text-warning empty:hidden"
			>
				{kept ? "Baris yang berisi tidak dihapus" : null}
			</p>
		</Field>
	);
}
