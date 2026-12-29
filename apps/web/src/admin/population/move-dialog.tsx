import { useState } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { PageError, PageLoading, SaveButton } from "@/admin/page";
import { ChangeDate, TextField } from "@/admin/population/change-fields";
import { ChangeFailure, WhatIsFinal } from "@/admin/population/change-form";
import {
	headerInput,
	headerProblem,
	isActive,
} from "@/admin/population/event-draft";
import { headOf, PlaceName, useToday } from "@/admin/population/facts";
import { PlacePicker } from "@/admin/population/place-picker";
import { useChangeForm } from "@/admin/population/use-change-form";
import { enterGoesOn } from "@/admin/population/use-form-errors";
import { useAfterChange, useFamilies } from "@/admin/population/with-family";
import { leaveForm } from "@/admin/unsaved-guard";
import type { FamilyDetail, MoveInput } from "@/api/generated/model";
import { moveFamilies } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { messageFor } from "@/lib/errors";

/** Its head, or who was the head of one that nobody lives in any more. */
const nameOf = (family: FamilyDetail) =>
	headOf(family) ??
	family.members.find(({ relationship }) => relationship === "head")?.name ??
	"Keluarga yang kosong";

interface Props {
	onClose: () => void;
	onMoved?: () => void;
}

/** One Family or many go to another RT of the Village on one day (D-73). */
export function MoveDialog({
	ids,
	onClose,
	onMoved,
}: Readonly<
	// Which Families; `null` while none does.
	Props & { ids: readonly string[] | null }
>) {
	return (
		<Dialog
			open={ids !== null}
			onOpenChange={(open) => !open && leaveForm(onClose)}
		>
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md">
				<DialogHeader>
					<DialogTitle className="pr-8">Pindah RT</DialogTitle>
					<DialogDescription>
						Untuk keluarga yang pindah ke RT lain di desa ini. Semua anggotanya
						ikut.
					</DialogDescription>
				</DialogHeader>
				{ids ? <Load ids={ids} onClose={onClose} onMoved={onMoved} /> : null}
			</DialogContent>
		</Dialog>
	);
}

function Load({ ids, ...props }: Readonly<Props & { ids: readonly string[] }>) {
	// Families that are ticked behind the dialog do not change what it is about.
	const [chosen] = useState(ids);
	const { families, loading, error, readAgain } = useFamilies(chosen);
	if (loading) return <PageLoading />;
	if (error) return <PageError>{errorMessage(error)}</PageError>;
	return <Form families={families} readAgain={readAgain} {...props} />;
}

function Form({
	families: all,
	readAgain,
	onClose,
	onMoved,
}: Readonly<
	Props & { families: FamilyDetail[]; readAgain: () => Promise<unknown> }
>) {
	const today = useToday();
	const { toChange } = useAfterChange();
	const [rtId, setRtId] = useState("");
	const [address, setAddress] = useState("");
	const [released, setReleased] = useState<readonly string[]>([]);
	const families = all.filter(({ id }) => !released.includes(id));
	const isThere = ({ place }: FamilyDetail) => place.rt_id === rtId;
	// By another change since it was chosen in the list.
	const isEmptied = ({ members }: FamilyDetail) => !members.some(isActive);
	const cannotGo = (family: FamilyDetail) =>
		isEmptied(family)
			? "Tidak ada lagi yang tinggal di sini"
			: isThere(family)
				? "Sudah di RT tujuan"
				: null;
	// An address is one Family's.
	const alone = families.length === 1;
	const of = useChangeForm<MoveInput>({
		draft: [rtId, address, released],
		read: (header) => ({
			input: {
				header: headerInput(header),
				families: families.map(({ id, updated_at }) => ({
					family: id,
					updated_at,
				})),
				rt_id: rtId,
				address: alone ? address : null,
			},
			errors: {
				...headerProblem(header, today),
				...(!rtId
					? { rt_id: "required" }
					: families.some(isThere)
						? { rt_id: "same_rt" }
						: {}),
				// Marked at the Families themselves.
				...(families.some(isEmptied) ? { families: "invalid" } : {}),
			},
		}),
		record: moveFamilies,
		readAgain,
		done: "Pindah RT dicatat.",
		onSaved: () => {
			onMoved?.();
			onClose();
		},
		onSavedEarlier: toChange,
	});
	const { errors, setError } = of;
	return (
		<form
			ref={of.form}
			noValidate
			autoComplete="off"
			onSubmit={of.submit}
			onKeyDown={enterGoesOn}
			className="grid gap-4"
		>
			<div inert={of.pending} className="grid gap-4">
				<ul
					aria-label="Keluarga yang pindah"
					className="max-h-52 divide-y overflow-y-auto rounded-lg border text-sm/relaxed"
				>
					{families.map((family) => (
						<li
							key={family.id}
							className="flex items-start justify-between gap-3 px-3 py-2"
						>
							<span className="grid min-w-0">
								<span className="font-medium wrap-anywhere">
									{nameOf(family)}
								</span>
								<span className="text-muted-foreground">
									<PlaceName place={family.place} />
								</span>
								<span className="text-warning empty:hidden">
									{cannotGo(family)}
								</span>
							</span>
							{cannotGo(family) && !alone ? (
								<Button
									type="button"
									variant="outline"
									size="sm"
									// Where the form goes when it cannot be moved.
									name={isEmptied(family) ? "families" : undefined}
									aria-label={`Lepaskan ${nameOf(family)}`}
									onClick={() => {
										setReleased([...released, family.id]);
										setError("rt_id", null);
										setError("families", null);
										// The button that was pressed is gone.
										const next = of.form.current?.elements.namedItem("rt_id");
										if (next instanceof HTMLElement) next.focus();
									}}
								>
									Lepaskan
								</Button>
							) : null}
						</li>
					))}
				</ul>
				<ChangeDate of={of} label="Tanggal pindah" what="Perubahan" />
				<Field data-invalid={errors.rt_id ? true : undefined}>
					<FieldLabel htmlFor="rt_id">RT tujuan</FieldLabel>
					<PlacePicker
						id="rt_id"
						name="rt_id"
						placeholder="Pilih RT"
						value={rtId}
						aria-invalid={errors.rt_id ? true : undefined}
						aria-describedby={errors.rt_id ? "rt_id-pesan" : undefined}
						onChange={(id) => {
							setRtId(id);
							setError("rt_id", null);
						}}
					/>
					{errors.rt_id ? (
						<FieldError id="rt_id-pesan">{messageFor(errors.rt_id)}</FieldError>
					) : null}
				</Field>
				{alone ? (
					<TextField
						name="address"
						label="Alamat baru (jalan atau rumah)"
						help="Kosongkan kalau alamatnya tetap."
						value={address}
						error={errors.address}
						onChange={(text) => {
							setAddress(text);
							setError("address", null);
						}}
					/>
				) : null}
			</div>
			<WhatIsFinal />
			<ChangeFailure of={of} />
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={of.pending}
					onClick={() => leaveForm(onClose)}
				>
					Batal
				</Button>
				<SaveButton pending={of.pending} />
			</DialogFooter>
			{of.guard}
		</form>
	);
}
