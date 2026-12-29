import { useState } from "react";
import { FormSection } from "@/admin/page";
import {
	ChangeDate,
	ListField,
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
import { useChangeForm } from "@/admin/population/use-change-form";
import {
	FamilySection,
	type OfFamily,
	useAfterChange,
	WithFamily,
} from "@/admin/population/with-family";
import type { DeathInput, PopulationLists } from "@/api/generated/model";
import { recordDeath } from "@/api/generated/population/population";

interface Props {
	family?: string;
	/** Who is chosen at first. */
	resident?: string;
}

/** The death of one member of a Family (D-80). */
export function DeathForm({ family, resident }: Readonly<Props>) {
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
	resident = "",
	lists,
}: Readonly<OfFamily & Pick<Props, "resident"> & { lists: PopulationLists }>) {
	const today = useToday();
	const { toFamily, toChange } = useAfterChange();
	const members = family.members.filter(isActive);
	const [chosen, setChosen] = useState(resident);
	const [place, setPlace] = useState("");
	const [newHead, setNewHead] = useState(NO_HEAD);
	// Somebody else may have recorded something of them in the meantime.
	const who = members.find(({ id }) => id === chosen);
	const going = who ? [who.id] : [];
	const of = useChangeForm<DeathInput>({
		draft: [chosen, place, newHead],
		read: (header) => {
			const head = newHeadInput(family, going, newHead, "new_head");
			return {
				input: {
					header: headerInput(header),
					resident: chosen,
					updated_at: family.updated_at,
					place,
					new_head: head.input,
				},
				errors: {
					...(who ? {} : { resident: "required" }),
					...headerProblem(header, today, who ? [who] : []),
					...head.errors,
				},
			};
		},
		record: recordDeath,
		readAgain,
		done: "Kematian dicatat.",
		onSaved: () => toFamily(family.id),
		onSavedEarlier: toChange,
	});
	return (
		<ChangeForm of={of}>
			<FamilySection family={family} />
			<FormSection title="Kematian">
				<ListField
					name="resident"
					label="Siapa yang meninggal"
					none="Pilih orangnya"
					value={who?.id ?? ""}
					error={of.errors.resident}
					options={members.map(({ id, name }) => ({ value: id, label: name }))}
					onChange={(id) => {
						setChosen(id);
						of.setError("resident", null);
					}}
				/>
				<ChangeDate of={of} label="Tanggal meninggal" />
				<OutsidePlace
					name="place"
					label="Tempat meninggal"
					value={place}
					error={of.errors.place}
					onChange={(text) => {
						setPlace(text);
						of.setError("place", null);
					}}
				/>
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
