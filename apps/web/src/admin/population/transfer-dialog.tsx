import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type FormEvent, useId, useState } from "react";
import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { FamilyPicker, FamilySummary } from "@/admin/population/family-search";
import { refreshPopulation } from "@/admin/population/forget";
import { WithLists } from "@/admin/population/lists";
import { errorCode } from "@/api/fetcher";
import type {
	FamilyDetail,
	FamilyRow,
	MemberDetail,
	Relationship,
	ResidentDetail,
} from "@/api/generated/model";
import {
	getResident,
	transferResident,
} from "@/api/generated/population/population";
import { Button, ButtonLink } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { NativeSelect } from "@/components/ui/native-select";

const TIMEOUT_MS = 30_000;

const focusOnMount = (element: HTMLElement | null) => element?.focus();

/**
 * "Pindahkan ke keluarga lain": a marriage, or a card of the parents they are
 * still on (D-73). It asks for the Family and for the new relationship.
 */
export function TransferDialog({
	member,
	family,
	onClose,
	onMoved,
}: Readonly<{
	// Who moves; `null` while nobody does.
	member: MemberDetail | null;
	// The one they leave, as it is known now.
	family: FamilyDetail;
	onClose: () => void;
	onMoved?: (now: ResidentDetail) => void;
}>) {
	return (
		<Dialog open={member !== null} onOpenChange={(open) => !open && onClose()}>
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md">
				{member ? (
					<Content
						member={member}
						family={family}
						onClose={onClose}
						onMoved={onMoved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function Content({
	member,
	family,
	onClose,
	onMoved,
}: Readonly<{
	member: MemberDetail;
	family: FamilyDetail;
	onClose: () => void;
	onMoved?: (now: ResidentDetail) => void;
}>) {
	const others = family.members.filter(({ id }) => id !== member.id);
	const leads =
		member.relationship === "head" &&
		others.some(({ state }) => state === "active");
	return (
		<>
			<DialogHeader>
				<DialogTitle className="pr-8">Pindahkan {member.name}?</DialogTitle>
				<DialogDescription>
					{leads
						? "Kepala Keluarga tidak dapat dipindahkan selama masih ada anggota lain. Pilih dulu kepala yang baru."
						: others.length === 0
							? "Keluarga yang ditinggalkan ikut dihapus, karena tidak ada anggota lagi."
							: "Orang ini menjadi anggota terakhir di keluarga yang dipilih."}
				</DialogDescription>
			</DialogHeader>
			{leads ? (
				<DialogFooter>
					<Button type="button" variant="outline" onClick={onClose}>
						Batal
					</Button>
					<ButtonLink
						render={
							<Link
								to="/admin/kependudukan/keluarga/$id/ubah"
								params={{ id: family.id }}
							/>
						}
					>
						Ubah keluarga
					</ButtonLink>
				</DialogFooter>
			) : (
				<TransferForm
					member={member}
					family={family}
					onClose={onClose}
					onMoved={onMoved}
				/>
			)}
		</>
	);
}

function TransferForm({
	member,
	family,
	onClose,
	onMoved,
}: Readonly<{
	member: MemberDetail;
	family: FamilyDetail;
	onClose: () => void;
	onMoved?: (now: ResidentDetail) => void;
}>) {
	const id = useId();
	const client = useQueryClient();
	const [target, setTarget] = useState<FamilyRow | null>(null);
	const [chosen, setChosen] = useState<Relationship | "">("");
	const transfer = useMutation({
		mutationFn: async (to: FamilyRow): Promise<ResidentDetail> => {
			try {
				return await transferResident(
					member.id,
					{
						family_id: to.id,
						relationship: chosen as Relationship,
						updated_at: family.updated_at,
					},
					{ signal: AbortSignal.timeout(TIMEOUT_MS) },
				);
			} catch (error) {
				// The answer can be lost after the move: then they are there already.
				if (errorCode(error)) throw error;
				const now = await getResident(member.id).catch(() => null);
				if (now?.family.id !== to.id) throw error;
				return now;
			}
		},
		networkMode: "always",
		gcTime: 0,
	});

	async function submit(event: FormEvent) {
		event.preventDefault();
		if (!target || !chosen || transfer.isPending) return;
		try {
			const now = await transfer.mutateAsync(target);
			toast.success(`${member.name} sudah dipindahkan.`);
			onClose();
			onMoved?.(now);
		} catch {
			// Shown in the form. What it was refused for may have changed since the
			// page was read, so it is read again below, and the next try uses that.
		}
		refreshPopulation(client);
	}

	return (
		<form className="grid gap-4" onSubmit={(event) => void submit(event)}>
			{target ? (
				<>
					<div className="flex items-start justify-between gap-3 rounded-lg border p-3 text-sm/relaxed">
						<FamilySummary family={target} />
						<Button
							type="button"
							variant="outline"
							size="sm"
							disabled={transfer.isPending}
							onClick={() => {
								setTarget(null);
								transfer.reset();
							}}
						>
							Ganti
						</Button>
					</div>
					<Field>
						<FieldLabel htmlFor={`${id}-relationship`}>
							Hubungan dengan kepala keluarga
						</FieldLabel>
						<WithLists>
							{({ relationship }) => (
								<NativeSelect
									id={`${id}-relationship`}
									ref={focusOnMount}
									required
									value={chosen}
									disabled={transfer.isPending}
									onChange={(event) =>
										setChosen(event.target.value as Relationship | "")
									}
								>
									<option value="">Pilih hubungan</option>
									{relationship
										// A Family has one head, and whoever joins comes after them.
										.filter(
											({ value }) => value !== "head" || !target.head_name,
										)
										.map(({ value, label }) => (
											<option key={value} value={value}>
												{label}
											</option>
										))}
								</NativeSelect>
							)}
						</WithLists>
					</Field>
				</>
			) : (
				<FamilyPicker
					label="Keluarga tujuan"
					except={[family.id]}
					onChoose={setTarget}
				/>
			)}
			{transfer.isError ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{errorCode(transfer.error) === "stale_write"
						? "Data keluarga ini baru saja diubah orang lain. Periksa lagi, lalu tekan Pindahkan."
						: actionMessage(transfer.error)}
				</p>
			) : null}
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<Button
					type="submit"
					disabled={!target || !chosen || transfer.isPending}
				>
					{transfer.isPending ? "Memindahkan…" : "Pindahkan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
