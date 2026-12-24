import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { PlusIcon, TrashIcon } from "lucide-react";
import { type FormEvent, useRef, useState } from "react";
import { toast } from "sonner";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { Empty, RefreshFailed } from "@/admin/government/shared";
import { OrderButtons } from "@/admin/order-buttons";
import { AdminPage, FormBar, PageError, PageLoading } from "@/admin/page";
import { RequirePermission } from "@/admin/require-permission";
import { leaveForm, useUnsavedGuard } from "@/admin/unsaved-guard";
import {
	getListInstitutionsQueryKey,
	useCreateInstitution,
	useDeleteInstitution,
	useListInstitutions,
	useReorderInstitutions,
	useUpdateInstitution,
} from "@/api/generated/institutions/institutions";
import type { Institution } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardAction,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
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
import { Textarea } from "@/components/ui/textarea";
import { move } from "@/lib/reorder";

export const Route = createFileRoute("/admin/desa/lembaga")({
	component: () => {
		useDocumentTitle("Lembaga desa");
		return (
			<RequirePermission permission="village.manage">
				<InstitutionsPage />
			</RequirePermission>
		);
	},
});

const NEW_INSTITUTION = "new";
const MEMBERS_MAX = 100;

const HEAD = {
	title: "Lembaga desa",
	description:
		"Badan di luar pemerintah desa. Pengurusnya tidak menandatangani surat.",
};

function InstitutionsPage() {
	const queryClient = useQueryClient();
	const institutions = useListInstitutions();
	const reorder = useReorderInstitutions();
	const [selected, setSelected] = useState<string | null>(null);

	if (institutions.isError && !institutions.data) {
		return (
			<AdminPage {...HEAD}>
				<PageError>{errorMessage(institutions.error)}</PageError>
			</AdminPage>
		);
	}
	if (!institutions.data) {
		return (
			<AdminPage {...HEAD}>
				<PageLoading />
			</AdminPage>
		);
	}
	const list = institutions.data;
	const current =
		selected === NEW_INSTITUTION
			? null
			: (list.find((i) => i.id === selected) ?? list[0] ?? null);
	const currentKey = current?.id ?? NEW_INSTITUTION;
	const refresh = () =>
		queryClient.invalidateQueries({ queryKey: getListInstitutionsQueryKey() });

	async function moveInstitution(from: number, to: number) {
		const ids = move(
			list.map((i) => i.id),
			from,
			to,
		);
		try {
			await reorder.mutateAsync({ data: { ids } });
		} catch (error) {
			toast.error(errorMessage(error));
		}
		await refresh();
	}

	return (
		<AdminPage
			{...HEAD}
			actions={
				<Button
					type="button"
					onClick={() => leaveForm(() => setSelected(NEW_INSTITUTION))}
				>
					<PlusIcon data-icon="inline-start" />
					Tambah lembaga
				</Button>
			}
		>
			{institutions.isRefetchError ? (
				<RefreshFailed onRetry={() => void institutions.refetch()} />
			) : null}

			<div className="grid items-start gap-4 md:grid-cols-[300px_1fr]">
				<Card size="sm">
					<CardContent className="grid gap-1">
						{list.length === 0 ? <Empty>Belum ada lembaga.</Empty> : null}
						{list.map((institution, index) => (
							<div key={institution.id} className="flex items-center gap-1">
								<Button
									type="button"
									variant="ghost"
									aria-current={institution.id === currentKey}
									className="h-auto min-w-0 flex-1 justify-start gap-2 py-2 text-left aria-[current=true]:ring-1 aria-[current=true]:ring-foreground/30"
									onClick={() => leaveForm(() => setSelected(institution.id))}
								>
									<span className="grid min-w-0 flex-1 leading-tight">
										<span className="truncate font-medium">
											{institution.name}
										</span>
										<span className="text-sm font-normal text-foreground/70">
											{institution.members.length} orang
										</span>
									</span>
								</Button>
								<OrderButtons
									index={index}
									count={list.length}
									label={institution.name}
									onMove={(to) => void moveInstitution(index, to)}
								/>
							</div>
						))}
					</CardContent>
				</Card>

				<InstitutionEditor
					key={`${currentKey}:${current?.updated_at ?? ""}`}
					institution={current}
					onSaved={async (saved) => {
						await refresh();
						setSelected(saved.id);
					}}
					onDeleted={async () => {
						await refresh();
						setSelected(null);
					}}
				/>
			</div>
		</AdminPage>
	);
}

interface MemberRow {
	key: number;
	name: string;
	role: string;
}

function InstitutionEditor({
	institution,
	onSaved,
	onDeleted,
}: Readonly<{
	institution: Institution | null;
	onSaved: (saved: Institution) => Promise<void>;
	onDeleted: () => Promise<void>;
}>) {
	const create = useCreateInstitution();
	const update = useUpdateInstitution();
	const remove = useDeleteInstitution();
	const nextKey = useRef(0);
	const newRow = (name: string, role: string): MemberRow => {
		nextKey.current += 1;
		return { key: nextKey.current, name, role };
	};
	const [name, setName] = useState(institution?.name ?? "");
	const [abbreviation, setAbbreviation] = useState(
		institution?.abbreviation ?? "",
	);
	const [description, setDescription] = useState(
		institution?.description ?? "",
	);
	const [members, setMembers] = useState<MemberRow[]>(() =>
		(institution?.members ?? []).map((m) => newRow(m.name, m.role)),
	);
	const [half, setHalf] = useState<number | null>(null);
	const [confirmDelete, setConfirmDelete] = useState(false);
	const pending = create.isPending || update.isPending;

	const guard = useUnsavedGuard(
		{
			name,
			abbreviation,
			description,
			members: members.map((m) => [m.name, m.role]),
		},
		institution?.updated_at ?? null,
	);

	function edit(key: number, change: Partial<Omit<MemberRow, "key">>) {
		setMembers(members.map((m) => (m.key === key ? { ...m, ...change } : m)));
	}

	async function save(event: FormEvent) {
		event.preventDefault();
		// A row left blank is dropped; a half-filled one is pointed at.
		const filled = members.filter((m) => m.name.trim() || m.role.trim());
		const half = filled.find((m) => !m.name.trim() || !m.role.trim());
		setHalf(half?.key ?? null);
		if (half) return;
		const data = {
			name: name.trim(),
			abbreviation: abbreviation.trim() || null,
			description: description.trim() || null,
			members: filled.map((m) => ({
				name: m.name.trim(),
				role: m.role.trim(),
			})),
		};
		try {
			const saved = institution
				? await update.mutateAsync({
						id: institution.id,
						data: { ...data, updated_at: institution.updated_at },
					})
				: await create.mutateAsync({ data });
			toast.success("Lembaga disimpan.");
			await onSaved(saved);
		} catch (error) {
			toast.error(errorMessage(error));
		}
	}

	async function destroy(target: Institution) {
		try {
			await remove.mutateAsync({ id: target.id });
			toast.success("Lembaga dihapus.");
			setConfirmDelete(false);
			await onDeleted();
		} catch (error) {
			setConfirmDelete(false);
			toast.error(errorMessage(error));
		}
	}

	return (
		<form onSubmit={save} className="grid gap-4">
			<Card>
				<CardHeader>
					<CardTitle>
						{institution ? institution.name : "Lembaga baru"}
					</CardTitle>
				</CardHeader>
				<CardContent className="grid gap-4">
					<Field>
						<FieldLabel htmlFor="institution-name">Nama lembaga</FieldLabel>
						<Input
							id="institution-name"
							required
							maxLength={150}
							autoComplete="off"
							value={name}
							onChange={(e) => setName(e.target.value)}
						/>
					</Field>
					<Field className="max-w-xs">
						<FieldLabel htmlFor="institution-abbreviation">
							Singkatan
						</FieldLabel>
						<Input
							id="institution-abbreviation"
							maxLength={20}
							autoComplete="off"
							value={abbreviation}
							onChange={(e) => setAbbreviation(e.target.value)}
						/>
					</Field>
					<Field>
						<FieldLabel htmlFor="institution-description">Deskripsi</FieldLabel>
						<Textarea
							id="institution-description"
							maxLength={1000}
							rows={3}
							value={description}
							onChange={(e) => setDescription(e.target.value)}
						/>
					</Field>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Pengurus/anggota</CardTitle>
					<CardDescription>
						Urutan di sini adalah urutan di situs publik.
					</CardDescription>
					<CardAction>
						<Button
							type="button"
							variant="outline"
							size="sm"
							disabled={members.length >= MEMBERS_MAX}
							onClick={() => setMembers([...members, newRow("", "")])}
						>
							<PlusIcon data-icon="inline-start" />
							Tambah pengurus
						</Button>
					</CardAction>
				</CardHeader>
				<CardContent>
					{members.length === 0 ? (
						<Empty>Belum ada pengurus.</Empty>
					) : (
						<ul className="grid gap-3 max-sm:divide-y max-sm:[&>li]:pb-3">
							{members.map((member, index) => (
								<li
									key={member.key}
									className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto]"
								>
									<Input
										aria-label={`Nama pengurus ${index + 1}`}
										placeholder="Nama"
										maxLength={100}
										autoComplete="off"
										value={member.name}
										aria-invalid={
											half === member.key && !member.name.trim()
												? true
												: undefined
										}
										onChange={(e) => edit(member.key, { name: e.target.value })}
									/>
									<Input
										aria-label={`Jabatan pengurus ${index + 1}`}
										placeholder="Jabatan"
										className="max-sm:row-start-2"
										maxLength={100}
										autoComplete="off"
										value={member.role}
										aria-invalid={
											half === member.key && !member.role.trim()
												? true
												: undefined
										}
										onChange={(e) => edit(member.key, { role: e.target.value })}
									/>
									<div className="flex whitespace-nowrap max-sm:row-span-2 max-sm:flex-col">
										<OrderButtons
											index={index}
											count={members.length}
											label={`pengurus ${index + 1}`}
											onMove={(to) => setMembers(move(members, index, to))}
										/>
										<Button
											type="button"
											variant="ghost"
											size="icon"
											aria-label={`Hapus pengurus ${index + 1}`}
											onClick={() =>
												setMembers(members.filter((m) => m.key !== member.key))
											}
										>
											<TrashIcon aria-hidden="true" />
										</Button>
									</div>
									{half === member.key ? (
										<p
											role="alert"
											className="col-span-full text-sm text-destructive"
										>
											Isi nama dan jabatan pengurus {index + 1}, atau hapus
											barisnya.
										</p>
									) : null}
								</li>
							))}
						</ul>
					)}
				</CardContent>
			</Card>

			<FormBar className="mb-0 justify-between md:mb-0">
				<Button type="submit" disabled={pending || !name.trim()}>
					{pending ? "Menyimpan…" : "Simpan"}
				</Button>
				{institution ? (
					<Button
						type="button"
						variant="ghost"
						onClick={() => setConfirmDelete(true)}
					>
						<TrashIcon data-icon="inline-start" />
						Hapus lembaga
					</Button>
				) : null}
			</FormBar>

			{guard}

			<Dialog open={confirmDelete} onOpenChange={setConfirmDelete}>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>Hapus lembaga</DialogTitle>
						<DialogDescription>
							Hapus {institution?.name} beserta daftar pengurusnya? Lembaga yang
							sudah dihapus tidak dapat dikembalikan.
						</DialogDescription>
					</DialogHeader>
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							onClick={() => setConfirmDelete(false)}
						>
							Batal
						</Button>
						<Button
							type="button"
							variant="destructive"
							disabled={remove.isPending}
							onClick={() => institution && void destroy(institution)}
						>
							Hapus
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</form>
	);
}
