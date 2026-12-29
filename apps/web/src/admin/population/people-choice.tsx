import { useId } from "react";
import { wordsOf } from "@/admin/population/facts";
import type { MemberDetail, PopulationLists } from "@/api/generated/model";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldError } from "@/components/ui/field";
import { Label } from "@/components/ui/label";

/** Chooses some of a Family's people, or everyone at once. */
export function PeopleChoice({
	legend,
	all,
	members,
	lists,
	chosen,
	error,
	onChange,
}: Readonly<{
	legend: string;
	all: string;
	members: readonly MemberDetail[];
	lists: PopulationLists;
	chosen: readonly string[];
	error?: string;
	onChange: (ids: string[]) => void;
}>) {
	const id = useId();
	const everyone = chosen.length === members.length;
	return (
		<fieldset
			className="grid gap-1"
			aria-describedby={error ? `${id}-pesan` : undefined}
		>
			<legend className="mb-1.5 text-sm font-medium">{legend}</legend>
			<div className="divide-y rounded-lg border bg-card">
				{members.length > 1 ? (
					<Label className="gap-2.5 px-3 py-2.5">
						<Checkbox
							checked={everyone}
							onCheckedChange={(on) =>
								onChange(on ? members.map((member) => member.id) : [])
							}
						/>
						{all}
					</Label>
				) : null}
				{members.map((member) => (
					<Label key={member.id} className="gap-2.5 px-3 py-2.5 font-normal">
						<Checkbox
							// Where the form goes when nobody is chosen.
							name="residents"
							aria-invalid={error ? true : undefined}
							checked={chosen.includes(member.id)}
							onCheckedChange={(on) =>
								onChange(
									on
										? [...chosen, member.id]
										: chosen.filter((one) => one !== member.id),
								)
							}
						/>
						<span className="wrap-anywhere">
							{member.name}{" "}
							<span className="text-muted-foreground">
								{wordsOf(lists.relationship, member.relationship)}
							</span>
						</span>
					</Label>
				))}
			</div>
			{error ? <FieldError id={`${id}-pesan`}>{error}</FieldError> : null}
		</fieldset>
	);
}
