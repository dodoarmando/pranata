import { useState } from "react";
import { FormSection } from "@/admin/page";
import {
	ChangeDate,
	CorrectionField,
	OutsidePlace,
} from "@/admin/population/change-fields";
import { ChangeForm } from "@/admin/population/change-form";
import {
	headerInput,
	headerProblem,
	isActive,
	NO_HEAD,
	newHeadInput,
} from "@/admin/population/event-draft";
import { useToday } from "@/admin/population/facts";
import { WithLists } from "@/admin/population/lists";
import { NewHeadFields } from "@/admin/population/new-head-fields";
import { PeopleChoice } from "@/admin/population/people-choice";
import { useChangeForm } from "@/admin/population/use-change-form";
import {
	FamilySection,
	type OfFamily,
	useAfterChange,
	WithFamily,
} from "@/admin/population/with-family";
import type { DepartureInput, PopulationLists } from "@/api/generated/model";
import { recordDeparture } from "@/api/generated/population/population";

interface Props {
	family?: string;
	/** Who is chosen at first. */
	resident?: string;
}

/** A Family, or some of its members, leave the Village (D-80). */
export function DepartureForm({ family, resident }: Readonly<Props>) {
	return (
		<WithFamily id={family}>
			{(of) => (
				<WithLists>
					{(lists) => <Form {...of} resident={resident} lists={lists} />}
				</WithLists>
			)}
		</WithFamily>
	);
}

function Form({
	family,
	readAgain,
	resident,
	lists,
}: Readonly<OfFamily & Pick<Props, "resident"> & { lists: PopulationLists }>) {
	const today = useToday();
	const { toFamily, toChange } = useAfterChange();
	const members = family.members.filter(isActive);
	const [chosen, setChosen] = useState<readonly string[]>(
		resident ? [resident] : [],
	);
	const [to, setTo] = useState("");
	const [newHead, setNewHead] = useState(NO_HEAD);
	// Somebody else may have recorded something of them in the meantime.
	const leaving = members.filter(({ id }) => chosen.includes(id));
	const going = leaving.map(({ id }) => id);
	const of = useChangeForm<DepartureInput>({
		draft: [chosen, to, newHead],
		read: (header) => {
			const head = newHeadInput(family, going, newHead, "new_head");
			return {
				input: {
					header: headerInput(header),
					family: family.id,
					updated_at: family.updated_at,
					residents: going,
					to,
					new_head: head.input,
				},
				errors: {
					...(going.length > 0 ? {} : { residents: "required" }),
					...headerProblem(header, today, leaving),
					...head.errors,
				},
			};
		},
		record: recordDeparture,
		readAgain,
		done: "Kepindahan dicatat.",
		onSaved: () => toFamily(family.id),
		onSavedEarlier: toChange,
	});
	return (
		<ChangeForm of={of}>
			<FamilySection family={family} />
			<FormSection
				title="Kepindahan"
				description="Pindah keluar dari desa. Untuk pindah ke RT lain di desa ini, catat Pindah RT dari halaman keluarganya."
			>
				<PeopleChoice
					legend="Siapa yang pindah"
					all="Seluruh keluarga"
					members={members}
					lists={lists}
					chosen={going}
					error={of.errors.residents ? "Pilih siapa yang pindah." : undefined}
					onChange={(ids) => {
						setChosen(ids);
						of.setError("residents", null);
					}}
				/>
				<ChangeDate of={of} label="Tanggal pindah" />
				<OutsidePlace
					name="to"
					label="Pindah ke"
					value={to}
					error={of.errors.to}
					onChange={(text) => {
						setTo(text);
						of.setError("to", null);
					}}
				/>
				<CorrectionField of={of}>
					Centang hanya untuk orang yang sebenarnya tidak pernah tinggal di desa
					ini, tetapi terlanjur tercatat.
				</CorrectionField>
			</FormSection>
			<NewHeadFields
				family={family}
				going={going}
				draft={newHead}
				setDraft={setNewHead}
				of={of}
				field="new_head"
				lists={lists}
			/>
		</ChangeForm>
	);
}
