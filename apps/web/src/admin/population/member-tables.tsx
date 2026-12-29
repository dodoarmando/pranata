import { ChevronDownIcon, PlusIcon } from "lucide-react";
import {
	type KeyboardEvent,
	type ReactNode,
	type RefObject,
	useCallback,
	useId,
	useMemo,
	useState,
} from "react";
import { flushSync } from "react-dom";
import { useToday } from "@/admin/population/facts";
import {
	emptyMember,
	type FieldErrors,
	fillFromNik,
	isNumber,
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
	type Returns,
	type RowProps,
} from "@/admin/population/member-grid";
import { useHamletTerm } from "@/admin/population/place-picker";
import { openRecorded } from "@/admin/population/recorded-family";
import {
	RemoveDialog,
	type RemoveEffect,
} from "@/admin/population/remove-dialog";
import { typedInto } from "@/admin/population/returning";
import { enterGoesOn } from "@/admin/population/use-form-errors";
import {
	type Lookup,
	nameQuery,
	nikQuery,
} from "@/admin/population/use-lookup";
import type { PopulationLists, ResidentState } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import { messageFor } from "@/lib/errors";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

/** Whether something is wrong in the table that is folded at first. */
export const isExtraError = (field: string) => /\.(reads|notes)$/.test(field);

/** "Tambah anggota", in the bar of the form. */
export function AddMember(
	props: Readonly<{ disabled: boolean; onClick: () => void }>,
) {
	return (
		<Button
			type="button"
			variant="outline"
			className="max-sm:w-9 max-sm:px-0 max-sm:has-data-[icon=inline-start]:pl-0"
			{...props}
		>
			<PlusIcon data-icon="inline-start" />
			<span className="max-sm:sr-only">Tambah anggota</span>
		</Button>
	);
}

/**
 * The rows of a form's people as the family card has them, in three tables, and
 * what is typed, looked up, added and removed in them.
 */
export function useMemberTables({
	form,
	members,
	setMembers,
	errors,
	setErrors,
	setError,
	lookup,
	lists,
	mayRemove = () => true,
	returns,
	states,
}: Readonly<{
	form: RefObject<HTMLFormElement | null>;
	members: MemberDraft[];
	setMembers: (update: (members: MemberDraft[]) => MemberDraft[]) => void;
	errors: FieldErrors;
	setErrors: (errors: FieldErrors) => void;
	setError: (field: string, code: string | null) => void;
	lookup: Lookup;
	lists: PopulationLists;
	/** Whether a row may go. The only one never does. */
	mayRemove?: (member: MemberDraft) => boolean;
	returns?: Returns;
	/** What became of everyone who is recorded, by their id. */
	states?: Readonly<Record<string, ResidentState>>;
}>): {
	/** Who somebody is, and whose. */
	tables: ReactNode;
	/** What the family card does not have, folded at first. */
	extras: ReactNode;
	openExtras: () => void;
	add: () => void;
	onKeyDown: (event: KeyboardEvent<HTMLFormElement>) => void;
	dialog: ReactNode;
} {
	const term = useHamletTerm();
	const today = useToday();
	const extrasId = useId();
	const [extrasOpen, setExtrasOpen] = useState(false);
	const [removing, setRemoving] = useState<number | null>(null);
	const options = useMemo(() => listOptions(lists), [lists]);
	const { look, found } = lookup;

	const change = useCallback<RowProps["onChange"]>(
		(index, fields) => {
			setMembers((all) =>
				all.map((member, at) =>
					at === index ? typedInto(member, fields) : member,
				),
			);
			for (const field of Object.keys(fields)) {
				setError(`members.${index}.${field}`, null);
				if (field === "relationship") setError("members", null);
			}
		},
		[setMembers, setError],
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
		flushSync(() => setMembers((all) => [...all, emptyMember()]));
		const control = form.current?.elements.namedItem(
			`members.${members.length}.name`,
		);
		if (control instanceof HTMLElement) control.focus();
	}

	const isRemovable = (member: MemberDraft | undefined) =>
		members.length > 1 && member !== undefined && mayRemove(member);
	const askToRemove = useCallback((index: number) => setRemoving(index), []);

	function remove(index: number) {
		setRemoving(null);
		setMembers((all) => all.filter((_, at) => at !== index));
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

	function onKeyDown(event: KeyboardEvent<HTMLFormElement>) {
		const { target } = event;
		if (event.altKey && target instanceof Element) {
			const name = target.getAttribute("name") ?? "";
			if (event.key === "Delete") {
				const at = /^members\.(\d+)\./.exec(name)?.[1];
				if (at && isRemovable(members[Number(at)])) askToRemove(Number(at));
				return;
			}
			if (event.key === "Enter") {
				event.preventDefault();
				openRecorded(event.currentTarget, name);
				return;
			}
		}
		enterGoesOn(event);
	}

	const rows = members.map(
		(member, index): RowProps => ({
			member,
			index,
			options,
			errors,
			found,
			term,
			onChange: change,
			onLeave: leave,
			onRemove: isRemovable(member) ? askToRemove : undefined,
			returns,
			state: states?.[member.id],
		}),
	);

	return {
		tables: (
			<>
				<section aria-label="Anggota keluarga">
					<div className="rounded-xl border bg-card">
						<GridHead className={PERSON_COLUMNS} columns={PERSON_HEADS} />
						<ol>
							{rows.map((row) => (
								<PersonRow key={row.member.id} {...row} />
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
							{rows.map((row) => (
								<FamilyRow key={row.member.id} {...row} />
							))}
						</ol>
					</div>
				</section>
			</>
		),
		extras: (
			<details
				open={extrasOpen}
				onToggle={(event) => setExtrasOpen(event.currentTarget.open)}
				className="group"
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
						{rows.map((row) => (
							<ExtraRow key={row.member.id} {...row} />
						))}
					</ol>
				</div>
			</details>
		),
		openExtras: () => setExtrasOpen(true),
		add,
		onKeyDown,
		dialog: (
			<RemoveDialog
				name={removing === null ? null : nameOf(members[removing], removing)}
				effect={removing === null ? "typed" : effectOf(removing)}
				onCancel={() => setRemoving(null)}
				onRemove={() => removing !== null && remove(removing)}
			/>
		),
	};
}
