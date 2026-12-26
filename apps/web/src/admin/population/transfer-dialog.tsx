import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type FormEvent, useEffect, useId, useState } from "react";
import { toast } from "sonner";
import { actionMessage, errorMessage } from "@/admin/government/error-message";
import { PlaceName } from "@/admin/population/facts";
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
	getSearchFamiliesUrl,
	searchFamilies,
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
import { Input } from "@/components/ui/input";
import { NativeSelect } from "@/components/ui/native-select";
import { formatCount } from "@/lib/format-count";

const TYPING_DELAY_MS = 300;
const TIMEOUT_MS = 30_000;
// More would leave the screen of a phone.
const SHOWN = 5;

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
				<TargetSearch leaving={family.id} onChoose={setTarget} />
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

// "Sutrisno", and under it where they live.
function FamilySummary({ family }: Readonly<{ family: FamilyRow }>) {
	return (
		<span className="grid min-w-0 gap-0.5 text-left">
			<span className="font-medium wrap-anywhere">
				{family.head_name ?? "Belum ada kepala keluarga"}
			</span>
			{family.matched_member ? (
				<span className="wrap-anywhere">Anggota: {family.matched_member}</span>
			) : null}
			<span className="text-muted-foreground wrap-anywhere">
				{`${family.members} jiwa · `}
				{family.address ? `${family.address}, ` : null}
				<PlaceName place={family.place} />
			</span>
		</span>
	);
}

function TargetSearch({
	leaving,
	onChoose,
}: Readonly<{ leaving: string; onChoose: (family: FamilyRow) => void }>) {
	const id = useId();
	const [typed, setTyped] = useState("");
	const [text, setText] = useState("");
	useEffect(() => {
		const timer = setTimeout(() => setText(typed.trim()), TYPING_DELAY_MS);
		return () => clearTimeout(timer);
	}, [typed]);
	const search = { filter: { text }, page: 1 };
	const found = useQuery({
		queryKey: [getSearchFamiliesUrl(), search],
		queryFn: ({ signal }) => searchFamilies(search, { signal }),
		enabled: text !== "",
	});
	const families = found.data?.families.filter((one) => one.id !== leaving);
	const total = (found.data?.total ?? 0) - (found.data?.families.length ?? 0);
	const others = total + (families?.length ?? 0);
	return (
		<div className="grid gap-3">
			<Field>
				<FieldLabel htmlFor={`${id}-search`}>Keluarga tujuan</FieldLabel>
				<Input
					id={`${id}-search`}
					ref={focusOnMount}
					type="search"
					placeholder="Nama anggota, NIK, atau nomor KK"
					autoComplete="off"
					spellCheck={false}
					maxLength={100}
					value={typed}
					onChange={(event) => setTyped(event.target.value)}
					onKeyDown={(event) => {
						// There is nothing to send before a Family is chosen.
						if (event.key === "Enter") event.preventDefault();
					}}
				/>
			</Field>
			{found.isError ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{errorMessage(found.error)}
				</p>
			) : null}
			{families ? (
				families.length === 0 ? (
					<p role="status" className="text-sm/relaxed text-muted-foreground">
						Tidak ada keluarga lain yang cocok.
					</p>
				) : (
					<ul className="divide-y rounded-lg border">
						{families.slice(0, SHOWN).map((family) => (
							<li key={family.id}>
								<Button
									type="button"
									variant="ghost"
									className="h-auto w-full justify-start rounded-none px-3 py-2 font-normal whitespace-normal"
									onClick={() => onChoose(family)}
								>
									<FamilySummary family={family} />
								</Button>
							</li>
						))}
					</ul>
				)
			) : null}
			{others > SHOWN ? (
				<p className="text-sm/relaxed text-muted-foreground">
					{formatCount(others)} keluarga cocok. Ketik nama lebih lengkap kalau
					yang dicari belum tampak.
				</p>
			) : null}
		</div>
	);
}
