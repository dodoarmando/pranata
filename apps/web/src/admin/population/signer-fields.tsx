import { type ReactNode, useId, useState } from "react";
import { actionMessage } from "@/admin/government/error-message";
import type { SignedPaper, SignerChoice, Signers } from "@/api/generated/model";
import { useGetSigners } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { NativeSelect } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { TENURE_KIND_LABELS } from "@/lib/tenure-labels";

/** The two who sign a book, by their Tenures (D-86). */
export type SignerIds = Pick<SignedPaper, "village_head" | "secretary">;

const PLACES = [
	{ place: "village_head", label: "Tanda tangan kiri: kepala desa" },
	{ place: "secretary", label: "Tanda tangan kanan: sekretaris" },
] as const;

const allOf = ({ village_head, secretary, others }: Signers) =>
	[village_head, secretary, ...others].filter((signer) => !!signer);

/**
 * Who signs: whom the User chose, as long as they hold their Position, or else
 * whom the API names. `null` leaves a line to sign on.
 */
export function signing(signers: Signers, chosen: SignerIds) {
	const all = allOf(signers);
	const at = (place: keyof SignerIds) =>
		(all.find(({ tenure }) => tenure === chosen[place]) ?? signers[place])
			?.tenure ?? null;
	return { village_head: at("village_head"), secretary: at("secretary") };
}

/** "Karto, Plt. Kepala Desa": the name and the title that are printed. */
function signerText({ name, title, kind }: SignerChoice): string {
	const mark = kind === "definitive" ? "" : `${TENURE_KIND_LABELS[kind]} `;
	return `${name}, ${mark}${title}`;
}

export function SignerFields({
	signers,
	chosen,
	disabled,
	onChange,
}: Readonly<{
	signers: Signers;
	chosen: SignerIds;
	disabled?: boolean;
	onChange: (chosen: SignerIds) => void;
}>) {
	const id = useId();
	const now = signing(signers, chosen);
	return PLACES.map(({ place, label }) => (
		<Field key={place}>
			<FieldLabel htmlFor={`${id}-${place}`}>{label}</FieldLabel>
			<NativeSelect
				id={`${id}-${place}`}
				value={now[place] ?? ""}
				disabled={disabled}
				onChange={(event) =>
					onChange({ ...chosen, [place]: event.target.value || null })
				}
			>
				{signers[place] ? null : (
					<option value="">Belum ada, tulis tangan</option>
				)}
				{allOf(signers).map((signer) => (
					<option key={signer.tenure} value={signer.tenure}>
						{signerText(signer)}
					</option>
				))}
			</NativeSelect>
		</Field>
	));
}

/**
 * The fields for who signs, filled in with whom the API names. `ids` is `null`
 * until it is known what the fields show, so that nothing else is printed.
 */
export function useSignerFields({
	enabled,
	disabled,
	onChange,
}: Readonly<{
	enabled: boolean;
	disabled: boolean;
	onChange?: () => void;
}>): { ids: SignerIds | null; fields: ReactNode } {
	const [chosen, setChosen] = useState<SignerIds>({});
	const { data, isError, isFetching, error, refetch } = useGetSigners({
		query: { enabled },
	});
	if (!enabled) return { ids: {}, fields: null };
	if (data) {
		return {
			ids: signing(data, chosen),
			fields: (
				<SignerFields
					signers={data}
					chosen={chosen}
					disabled={disabled}
					onChange={(next) => {
						setChosen(next);
						onChange?.();
					}}
				/>
			),
		};
	}
	return {
		ids: null,
		fields:
			isError && !isFetching ? (
				<div role="alert" className="grid justify-items-start gap-2">
					<span className="text-destructive">
						Daftar penanda tangan gagal dimuat. {actionMessage(error)}
					</span>
					<Button
						type="button"
						variant="outline"
						size="sm"
						onClick={() => void refetch()}
					>
						Coba lagi
					</Button>
				</div>
			) : (
				<Skeleton className="h-32 w-full" />
			),
	};
}
