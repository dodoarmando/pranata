import type { Dispatch, SetStateAction } from "react";
import {
	draftFromInput,
	type FormDraft,
	inputFromDraft,
	sameFamily,
} from "@/admin/population/family-draft";
import { useDraftSave } from "@/admin/population/use-draft-save";
import type { FamilyInput } from "@/api/generated/model";
import {
	createFamily,
	revealFamily,
	updateFamily,
} from "@/api/generated/population/population";

export interface SavedFamily {
	id: string;
	rt_id: string;
}

/** Saves the Family of a form; see `useDraftSave`. */
export function useFamilySave(
	form: Readonly<{
		draft: FormDraft;
		setDraft: Dispatch<SetStateAction<FormDraft>>;
		onSaved: (saved: SavedFamily) => void;
		onRefused: (error: unknown) => void;
		onLoaded: () => void;
	}>,
): ReturnType<typeof useDraftSave<FormDraft, FamilyInput>> {
	return useDraftSave({
		...form,
		inputOf: (draft) => inputFromDraft(draft).input,
		draftOf: draftFromInput,
		same: sameFamily,
		send: (input, request) =>
			input.updated_at
				? updateFamily(input.id, input, request)
				: createFamily(input, request),
		readStored: revealFamily,
		done: "Keluarga tersimpan.",
		onSaved: ({ id, rt_id }) => form.onSaved({ id, rt_id }),
	});
}
