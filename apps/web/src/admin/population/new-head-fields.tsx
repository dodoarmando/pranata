import { FormSection } from "@/admin/page";
import { ListField } from "@/admin/population/change-fields";
import {
	asksNewHead,
	followers,
	type NewHeadDraft,
	staying,
} from "@/admin/population/event-draft";
import { headOf } from "@/admin/population/facts";
import type { ChangeFormState } from "@/admin/population/use-change-form";
import type {
	FamilyDetail,
	PopulationLists,
	Relationship,
} from "@/api/generated/model";

/**
 * Asks who leads a Family once `going` have left it, and what everyone else is
 * to them (D-73). Nothing, when its head stays or nobody does.
 */
export function NewHeadFields({
	family,
	going,
	draft,
	setDraft,
	of: { errors, setError },
	field,
	lists,
}: Readonly<{
	family: FamilyDetail;
	going: readonly string[];
	draft: NewHeadDraft;
	setDraft: (draft: NewHeadDraft) => void;
	of: ChangeFormState;
	/** What the API calls it in this form. */
	field: string;
	lists: PopulationLists;
}>) {
	if (!asksNewHead(family.members, going)) return null;
	const stay = staying(family.members, going);
	const head = stay.find(({ id }) => id === draft.head);
	const others = stay.filter(({ id }) => id !== head?.id);
	return (
		<FormSection
			title="Kepala keluarga"
			description={`${headOf(family)} tidak lagi di keluarga ini. Pilih penggantinya.`}
		>
			<ListField
				name={`${field}.head`}
				label="Kepala keluarga yang baru"
				none="Pilih kepala keluarga"
				value={head?.id ?? ""}
				error={errors[`${field}.head`]}
				options={stay.map(({ id, name }) => ({ value: id, label: name }))}
				onChange={(id) => {
					const next = stay.find((member) => member.id === id);
					setDraft({
						head: id,
						relationships: next
							? followers(
									next,
									stay.filter((member) => member !== next),
								)
							: {},
					});
					setError(`${field}.head`, null);
				}}
			/>
			{head && others.length > 0 ? (
				<fieldset className="grid gap-4 sm:grid-cols-2">
					<legend className="mb-3 text-sm/relaxed text-muted-foreground">
						Isi hubungan anggota lain dengan {head.name}.
					</legend>
					{others.map(({ id, name }) => {
						const at = `${field}.relationships.${id}`;
						return (
							<ListField
								key={id}
								name={at}
								label={`Hubungan ${name}`}
								none="Pilih hubungan"
								value={draft.relationships[id] ?? ""}
								error={errors[at]}
								options={lists.relationship.filter(
									({ value }) => value !== "head",
								)}
								onChange={(value) => {
									setDraft({
										...draft,
										relationships: {
											...draft.relationships,
											[id]: value as Relationship | "",
										},
									});
									setError(at, null);
								}}
							/>
						);
					})}
				</fieldset>
			) : null}
		</FormSection>
	);
}
