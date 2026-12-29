import { useCallback, useMemo, useState } from "react";
import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { FormSection } from "@/admin/page";
import { CardFields } from "@/admin/population/card-fields";
import {
	ChangeDate,
	CorrectionField,
	OutsidePlace,
} from "@/admin/population/change-fields";
import { ChangeForm } from "@/admin/population/change-form";
import { moversOf } from "@/admin/population/change-words";
import {
	headerInput,
	headerProblem,
	isActive,
} from "@/admin/population/event-draft";
import { useToday } from "@/admin/population/facts";
import {
	emptyDraft,
	emptyMember,
	inputFromDraft,
	MEMBERS_MAX,
	type MemberDraft,
	typedNumber,
} from "@/admin/population/family-draft";
import { WithLists } from "@/admin/population/lists";
import type { Returns } from "@/admin/population/member-grid";
import {
	AddMember,
	isExtraError,
	useMemberTables,
} from "@/admin/population/member-tables";
import {
	type Confirmed,
	filledFrom,
	returningIn,
} from "@/admin/population/returning";
import { useChangeForm } from "@/admin/population/use-change-form";
import { cardQuery, nikQuery, useLookup } from "@/admin/population/use-lookup";
import {
	ChooseFamily,
	FamilySection,
	type OfFamily,
	useAfterChange,
	WithFamily,
} from "@/admin/population/with-family";
import { leaveForm } from "@/admin/unsaved-guard";
import type {
	ArrivalInput,
	MemberInput,
	PopulationLists,
} from "@/api/generated/model";
import {
	getResident,
	recordArrival,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";

/** People move into the Village: a new Family, or some who join one (D-80). */
export function ArrivalForm({ family }: Readonly<{ family?: string }>) {
	const [joining, setJoining] = useState(false);
	if (family) {
		return (
			<WithFamily id={family} mayBeEmpty>
				{(of) => (
					<WithLists>{(lists) => <Form join={of} lists={lists} />}</WithLists>
				)}
			</WithFamily>
		);
	}
	if (joining) {
		return (
			<>
				<ChooseFamily />
				<div>
					<Button
						type="button"
						variant="outline"
						onClick={() => setJoining(false)}
					>
						Kembali ke keluarga baru
					</Button>
				</div>
			</>
		);
	}
	return (
		<WithLists>
			{(lists) => (
				<Form
					join={null}
					onJoin={() => leaveForm(() => setJoining(true))}
					lists={lists}
				/>
			)}
		</WithLists>
	);
}

function Form({
	join,
	onJoin,
	lists,
}: Readonly<{
	/** The Family they join; `null` for a new one. */
	join: OfFamily | null;
	onJoin?: () => void;
	lists: PopulationLists;
}>) {
	const today = useToday();
	const { toFamily, toChange } = useAfterChange();
	const [draft, setDraft] = useState(() => {
		const leads = !join?.family.members.some(isActive);
		return { ...emptyDraft(""), members: [emptyMember(leads ? "head" : "")] };
	});
	const { members } = draft;
	const setMembers = useCallback(
		(update: (members: MemberDraft[]) => MemberDraft[]) =>
			setDraft((all) => ({ ...all, members: update(all.members) })),
		[],
	);
	const [from, setFrom] = useState("");
	const [confirmed, setConfirmed] = useState<Confirmed>({});
	const lookup = useLookup(draft.id);

	const { id: _, ...typed } = draft;
	const of = useChangeForm<ArrivalInput>({
		draft: [typed, from],
		read: (header) => {
			const { input, errors } = inputFromDraft(draft);
			const back = returningIn(
				members,
				(nik) => lookup.found({ nik }),
				confirmed,
			);
			return {
				input: {
					header: headerInput(header),
					from,
					family: join
						? {
								join: {
									family: join.family.id,
									updated_at: join.family.updated_at,
									members: input.members,
								},
							}
						: { new: input },
					returning: back.ids,
				},
				errors: {
					...headerProblem(header, today),
					...(join || draft.rt_id ? {} : { rt_id: "required" }),
					...entryErrors(input.members, headerInput(header).happened_on),
					...errors,
					...back.errors,
				},
			};
		},
		record: recordArrival,
		readAgain: join?.readAgain ?? (() => Promise.resolve()),
		done: "Kedatangan dicatat.",
		onSaved: (change) =>
			toFamily(moversOf(change)[0]?.after.family ?? draft.id),
		onSavedEarlier: toChange,
		onRefused: (wrong) => {
			if (Object.keys(wrong).some(isExtraError)) people.openExtras();
			// Somebody recorded it since the User left the field: say who has it.
			lookup.look(cardQuery(draft.card_number), true);
			for (const member of members) lookup.look(nikQuery(member), true);
		},
	});
	const { form, errors, setErrors, setError } = of;

	const returns = useMemo<Returns>(
		() => ({
			isBack: (nik, resident) => confirmed[typedNumber(nik)] === resident,
			confirm: async (index, { id, nik }, resident) => {
				try {
					// Before it counts: without it, what is recorded would be lost.
					const { resident: recorded } = await getResident(resident);
					setMembers((all) =>
						all.map((member) =>
							member.id === id ? filledFrom(member, recorded) : member,
						),
					);
				} catch (error) {
					toast.error(actionMessage(error));
					return;
				}
				setConfirmed((all) => ({ ...all, [typedNumber(nik)]: resident }));
				setError(`members.${index}.nik`, null);
				// The button that was pressed is gone.
				const control = form.current?.elements.namedItem(
					`members.${index}.nik`,
				);
				if (control instanceof HTMLElement) control.focus();
			},
		}),
		[confirmed, form, setError, setMembers],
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
		returns,
	});

	return (
		<ChangeForm
			of={of}
			onKeyDown={people.onKeyDown}
			buttons={
				<AddMember
					disabled={of.pending || members.length >= MEMBERS_MAX}
					onClick={people.add}
				/>
			}
			after={people.extras}
		>
			{join ? (
				<FamilySection
					family={join.family}
					description="Yang datang masuk ke keluarga ini."
				/>
			) : (
				<div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm/relaxed">
					<p>Yang datang dicatat sebagai keluarga baru.</p>
					<Button type="button" variant="outline" size="sm" onClick={onJoin}>
						Masuk ke keluarga yang sudah ada
					</Button>
				</div>
			)}
			<FormSection title="Kedatangan">
				<ChangeDate of={of} label="Tanggal datang" />
				<OutsidePlace
					name="from"
					label="Datang dari"
					value={from}
					error={errors.from}
					onChange={(text) => {
						setFrom(text);
						setError("from", null);
					}}
				/>
				<CorrectionField of={of}>
					Centang untuk orang yang sebenarnya sudah lama tinggal di desa ini,
					tetapi belum tercatat.
				</CorrectionField>
			</FormSection>
			{join ? null : (
				<CardFields
					draft={draft}
					setDraft={setDraft}
					rt={{}}
					ofEmptied={() => "Keluarga itu dipakai lagi."}
					errors={errors}
					setError={setError}
					lookup={lookup}
				/>
			)}
			{people.tables}
			{people.dialog}
		</ChangeForm>
	);
}

/** What has to be known of everyone who arrives, for the recap. */
function entryErrors(
	members: readonly MemberInput[],
	arrivedOn: string,
): Record<string, string> {
	const errors: Record<string, string> = {};
	members.forEach(({ birth_date, citizenship }, index) => {
		if (!birth_date) errors[`members.${index}.birth_date`] = "required";
		else if (arrivedOn && birth_date > arrivedOn) {
			errors[`members.${index}.birth_date`] = "born_after_arrival";
		}
		if (!citizenship) errors[`members.${index}.citizenship`] = "required";
	});
	return errors;
}
