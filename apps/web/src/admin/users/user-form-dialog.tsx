import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import { toast } from "sonner";
import { useSudo } from "@/admin/sudo";
import { SudoCancelled } from "@/admin/sudo-retry";
import { SECRET_RESULT } from "@/admin/users/secret-result";
import { ApiError, errorCode } from "@/api/fetcher";
import {
	getListOfficialsQueryKey,
	useListOfficials,
} from "@/api/generated/government/government";
import type {
	CreatedUser,
	CurrentUser,
	OfficialSummary,
	RoleDetail,
	UpdateUserRequest,
	UserSummary,
} from "@/api/generated/model";
import {
	getListUsersQueryKey,
	useCreateUser,
	useUpdateUser,
} from "@/api/generated/users/users";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import {
	Field,
	FieldDescription,
	FieldError,
	FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { messageFor } from "@/lib/errors";

export type UserFormTarget =
	| { kind: "create" }
	| { kind: "edit"; user: UserSummary };

// Only an Administrator may pick the Administrator Role, and nobody may hand
// out a Permission they lack. The API refuses both; the picker just does not
// offer them.
export function assignableRoles(
	roles: readonly RoleDetail[],
	me: CurrentUser,
): RoleDetail[] {
	if (me.role.is_administrator) return [...roles];
	return roles.filter(
		(role) =>
			!role.is_administrator &&
			role.permissions.every((permission) =>
				me.permissions.includes(permission),
			),
	);
}

// The Select item for "no Official". A real id is a uuid, so it never clashes.
const NO_OFFICIAL = "none";

// Officials a User may be linked to: active and free, or the one this User
// already is.
export function linkableOfficials(
	officials: readonly OfficialSummary[],
	editing: UserSummary | null,
): OfficialSummary[] {
	return officials.filter(
		(official) =>
			official.id === editing?.official?.id ||
			(official.is_active && !official.user),
	);
}

// The PATCH body. An absent key leaves a field alone: the API answers
// `own_role` for any role_id sent for yourself, even an unchanged one, and
// `official_id` is only sent when it changed (null removes the link).
export function buildUpdateBody(
	editing: UserSummary,
	input: {
		displayName: string;
		roleId: string;
		officialId: string | null;
		isSelf: boolean;
	},
): UpdateUserRequest {
	return {
		display_name: input.displayName.trim(),
		...(input.isSelf || input.roleId === editing.role.id
			? {}
			: { role_id: input.roleId }),
		...(input.officialId === (editing.official?.id ?? null)
			? {}
			: { official_id: input.officialId }),
	};
}

export function UserFormDialog({
	target,
	roles,
	me,
	onClose,
	onCreated,
}: Readonly<{
	target: UserFormTarget | null;
	roles: readonly RoleDetail[];
	me: CurrentUser;
	onClose: () => void;
	onCreated: (created: CreatedUser) => void;
}>) {
	return (
		<Dialog
			open={target !== null}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
		>
			<DialogContent>
				{target ? (
					<UserForm
						target={target}
						roles={roles}
						me={me}
						onClose={onClose}
						onCreated={onCreated}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function UserForm({
	target,
	roles,
	me,
	onClose,
	onCreated,
}: Readonly<{
	target: UserFormTarget;
	roles: readonly RoleDetail[];
	me: CurrentUser;
	onClose: () => void;
	onCreated: (created: CreatedUser) => void;
}>) {
	const queryClient = useQueryClient();
	const sudo = useSudo();
	const createUser = useCreateUser(SECRET_RESULT);
	const updateUser = useUpdateUser();
	const editing = target.kind === "edit" ? target.user : null;
	const isSelf = editing?.id === me.id;
	const [displayName, setDisplayName] = useState(editing?.display_name ?? "");
	const [username, setUsername] = useState("");
	const [usernameError, setUsernameError] = useState<string | null>(null);
	const [roleId, setRoleId] = useState<string | null>(editing?.role.id ?? null);
	const [officialId, setOfficialId] = useState<string | null>(
		editing?.official?.id ?? null,
	);
	const officials = useListOfficials();
	const officialItems = [
		{ value: NO_OFFICIAL, label: "Tidak terhubung" },
		...linkableOfficials(officials.data ?? [], editing).map((official) => ({
			value: official.id,
			label: official.name,
		})),
	];
	const pending = createUser.isPending || updateUser.isPending;

	// Someone editing a User whose current Role is outside the picker still sees
	// it selected; it simply cannot be chosen again.
	const options = assignableRoles(roles, me);
	const items = (
		editing && !options.some((r) => r.id === editing.role.id)
			? [...options, { id: editing.role.id, name: editing.role.name }]
			: options
	).map((role) => ({ value: role.id, label: role.name }));

	async function submit(event: FormEvent) {
		event.preventDefault();
		if (!roleId) return;
		setUsernameError(null);
		try {
			if (editing) {
				await sudo(() =>
					updateUser.mutateAsync({
						id: editing.id,
						data: buildUpdateBody(editing, {
							displayName,
							roleId,
							officialId,
							isSelf,
						}),
					}),
				);
				toast.success("Pengguna disimpan.");
				onClose();
			} else {
				const created = await sudo(() =>
					createUser.mutateAsync({
						data: {
							display_name: displayName.trim(),
							username: username.trim(),
							role_id: roleId,
							...(officialId ? { official_id: officialId } : {}),
						},
					}),
				);
				onClose();
				onCreated(created);
				// The dialog now holds the URL; do not keep it in the cache.
				createUser.reset();
			}
			await Promise.all([
				queryClient.invalidateQueries({ queryKey: getListUsersQueryKey() }),
				queryClient.invalidateQueries({
					queryKey: getListOfficialsQueryKey(),
				}),
			]);
		} catch (error) {
			if (error instanceof SudoCancelled) return;
			const taken = errorCode(error) === "username_taken";
			const refused =
				error instanceof ApiError
					? error.problem?.errors?.find((one) => one.field === "username")
					: undefined;
			if (taken || refused) {
				setUsernameError(messageFor(refused?.code ?? "username_taken"));
				return;
			}
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		}
	}

	return (
		<form onSubmit={submit} className="grid gap-4">
			<DialogHeader>
				<DialogTitle>
					{editing ? "Ubah pengguna" : "Tambah pengguna"}
				</DialogTitle>
				<DialogDescription>
					{editing
						? `@${editing.username}`
						: "Pengguna baru mendapat tautan akses untuk mengatur kata sandinya."}
				</DialogDescription>
			</DialogHeader>
			<Field>
				<FieldLabel htmlFor="user-display-name">Nama lengkap</FieldLabel>
				<Input
					id="user-display-name"
					required
					autoComplete="off"
					value={displayName}
					onChange={(e) => setDisplayName(e.target.value)}
				/>
			</Field>
			{editing ? null : (
				<Field data-invalid={usernameError ? true : undefined}>
					<FieldLabel htmlFor="user-username">Nama pengguna</FieldLabel>
					<Input
						id="user-username"
						required
						autoComplete="off"
						autoCapitalize="none"
						spellCheck={false}
						value={username}
						aria-invalid={usernameError ? true : undefined}
						aria-describedby="user-username-hint"
						onChange={(e) => setUsername(e.target.value)}
					/>
					{usernameError ? (
						<FieldError role="alert">{usernameError}</FieldError>
					) : null}
					<FieldDescription id="user-username-hint">
						Huruf kecil dan angka tanpa spasi, mis. sri.wahyuni. Tidak dapat
						diubah setelah dibuat.
					</FieldDescription>
				</Field>
			)}
			<Field>
				<FieldLabel htmlFor="user-role">Peran</FieldLabel>
				<Select
					items={items}
					value={roleId}
					disabled={isSelf}
					onValueChange={(value) => setRoleId(value)}
				>
					<SelectTrigger id="user-role" className="w-full">
						<SelectValue placeholder="Pilih peran" />
					</SelectTrigger>
					<SelectContent>
						{items.map((item) => (
							<SelectItem key={item.value} value={item.value}>
								{item.label}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
				{isSelf ? (
					<FieldDescription>
						Anda tidak dapat mengubah peran Anda sendiri.
					</FieldDescription>
				) : null}
			</Field>
			<Field>
				<FieldLabel htmlFor="user-official">
					Perangkat desa (opsional)
				</FieldLabel>
				<Select
					items={officialItems}
					value={officialId ?? NO_OFFICIAL}
					onValueChange={(value) =>
						setOfficialId(value === NO_OFFICIAL ? null : value)
					}
				>
					<SelectTrigger id="user-official" className="w-full">
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						{officialItems.map((item) => (
							<SelectItem key={item.value} value={item.value}>
								{item.label}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
			</Field>
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<Button
					type="submit"
					disabled={pending || !roleId || !displayName.trim()}
				>
					{pending ? "Menyimpan…" : "Simpan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
