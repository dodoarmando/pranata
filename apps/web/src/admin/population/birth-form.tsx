import { useState } from "react";
import { FormSection } from "@/admin/page";
import {
	ChangeDate,
	ListField,
	TextField,
} from "@/admin/population/change-fields";
import { ChangeForm } from "@/admin/population/change-form";
import {
	headerInput,
	headerProblem,
	isActive,
	parentsOf,
	withRelationship,
} from "@/admin/population/event-draft";
import { useToday } from "@/admin/population/facts";
import { WithLists } from "@/admin/population/lists";
import { useChangeForm } from "@/admin/population/use-change-form";
import {
	FamilySection,
	type OfFamily,
	useAfterChange,
	WithFamily,
} from "@/admin/population/with-family";
import type {
	BirthInput,
	MemberInput,
	PopulationLists,
	Relationship,
} from "@/api/generated/model";
import { recordBirth } from "@/api/generated/population/population";

// What a newborn can be to the head.
const OF_THE_HEAD = ["child", "grandchild", "relative", "other"];

/** A birth in one Family (D-80). */
export function BirthForm({ family }: Readonly<{ family?: string }>) {
	return (
		<WithFamily id={family}>
			{(of) => (
				<WithLists>{(lists) => <Form {...of} lists={lists} />}</WithLists>
			)}
		</WithFamily>
	);
}

function Form({
	family,
	readAgain,
	lists,
}: Readonly<OfFamily & { lists: PopulationLists }>) {
	const today = useToday();
	const { toFamily, toChange } = useAfterChange();
	const parents = parentsOf(family.members);
	const [child, setChild] = useState(() => ({
		name: "",
		sex: "",
		birth_place: "",
		relationship: "child",
		citizenship:
			family.members.find(
				(member) => member.relationship === "head" && isActive(member),
			)?.citizenship ?? "wni",
		...parents,
	}));
	const of = useChangeForm<BirthInput>({
		draft: child,
		read: (header) => {
			const errors = headerProblem(header, today);
			if (!child.sex) errors["child.sex"] = "required";
			return {
				input: {
					header: headerInput(header),
					family: family.id,
					updated_at: family.updated_at,
					child: {
						...child,
						// The list's own values.
						sex: child.sex as MemberInput["sex"],
						relationship: child.relationship as Relationship,
						citizenship: child.citizenship as MemberInput["citizenship"],
					},
				},
				errors,
			};
		},
		record: recordBirth,
		readAgain,
		done: "Kelahiran dicatat.",
		onSaved: () => toFamily(family.id),
		onSavedEarlier: toChange,
	});

	// Everything about a field of the child besides its label.
	const field = (name: keyof typeof child) => ({
		name: `child.${name}`,
		value: child[name],
		error: of.errors[`child.${name}`],
		onChange: (text: string) => {
			setChild((all) => ({ ...all, [name]: text }));
			of.setError(`child.${name}`, null);
		},
	});

	return (
		<ChangeForm of={of}>
			<FamilySection family={family} />
			<FormSection
				title="Bayi"
				description="Nama boleh menyusul. Selama kosong, tercatat sebagai Belum bernama."
			>
				<div className="grid gap-4 sm:grid-cols-2">
					<ChangeDate of={of} label="Tanggal lahir" />
					<TextField {...field("birth_place")} label="Tempat lahir" />
					<TextField {...field("name")} label="Nama" />
					<ListField
						{...field("sex")}
						label="Jenis kelamin"
						none="Pilih jenis kelamin"
						options={lists.sex}
					/>
					<ListField
						{...field("relationship")}
						label="Hubungan dengan kepala keluarga"
						options={lists.relationship.filter(({ value }) =>
							OF_THE_HEAD.includes(value),
						)}
						onChange={(relationship) =>
							setChild((all) => withRelationship(all, relationship, parents))
						}
					/>
					<ListField
						{...field("citizenship")}
						label="Kewarganegaraan"
						options={lists.citizenship}
					/>
				</div>
			</FormSection>
			<FormSection
				title="Orang tua"
				description="Diambil dari keluarga ini. Ganti kalau orang tuanya lain."
			>
				<div className="grid gap-4 sm:grid-cols-2">
					<TextField {...field("father_name")} label="Nama ayah" />
					<TextField {...field("mother_name")} label="Nama ibu" />
				</div>
			</FormSection>
		</ChangeForm>
	);
}
