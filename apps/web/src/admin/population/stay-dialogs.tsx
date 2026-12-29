import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useState } from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { SaveButton } from "@/admin/page";
import { NoteField, TextField } from "@/admin/population/change-fields";
import { useToday } from "@/admin/population/facts";
import { refreshPopulation } from "@/admin/population/forget";
import { leftProblem } from "@/admin/population/stay-draft";
import {
	enterGoesOn,
	fieldErrorsOf,
	useFormErrors,
} from "@/admin/population/use-form-errors";
import { sameReason } from "@/admin/population/void-draft";
import { leaveForm, useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError, errorCode } from "@/api/fetcher";
import type { StayDetail } from "@/api/generated/model";
import {
	endStay,
	getStay,
	voidStay,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

const TIMEOUT_MS = 30_000;

interface StayDialogProps {
	open: boolean;
	stay: StayDetail;
	onClose: () => void;
}

/** When somebody left, of whom that was not known yet. */
export function EndStayDialog({ stay, ...dialog }: Readonly<StayDialogProps>) {
	const today = useToday();
	return (
		<OneField
			{...dialog}
			title="Catat kepergian?"
			description="Orang ini lalu tidak dihitung lagi sebagai yang masih di sini. Catatannya tetap ada di buku."
			field="left_on"
			button="Simpan"
			done="Kepergian dicatat."
			problem={(text) =>
				text.trim() ? leftProblem(text, stay.arrived_on, today) : "required"
			}
			send={(text, signal) =>
				endStay(stay.id, { left_on: parseTypedDate(text) ?? "" }, { signal })
			}
			settled="stay_ended"
			isAsSent={(text, { left_on }) => left_on === parseTypedDate(text)}
			id={stay.id}
		>
			{({ text, setText, error }) => (
				<TextField
					name="left_on"
					label="Tanggal pergi"
					error={error}
					inputMode="numeric"
					placeholder="hh-bb-tttt"
					className="tabular-nums sm:w-40"
					value={text}
					onChange={setText}
					onBlur={() => {
						const day = parseTypedDate(text);
						if (day) setText(formatTypedDate(day));
					}}
				/>
			)}
		</OneField>
	);
}

/** For a stay that should never have been recorded (D-83). */
export function VoidStayDialog({ stay, ...dialog }: Readonly<StayDialogProps>) {
	return (
		<OneField
			{...dialog}
			title="Batalkan catatan ini?"
			description="Untuk catatan yang keliru dan tidak dapat diperbaiki lewat Ubah. Catatannya tetap terlihat di sini dengan alasannya, tetapi tidak dicetak di buku. Pembatalan tidak dapat ditarik kembali."
			field="reason"
			button="Batalkan catatan"
			done="Catatan dibatalkan."
			problem={(text) => (text.trim() ? null : "required")}
			send={(reason, signal) => voidStay(stay.id, { reason }, { signal })}
			settled="already_voided"
			isAsSent={(reason, { voided }) =>
				Boolean(voided && sameReason(reason, voided.reason))
			}
			id={stay.id}
		>
			{({ text, setText, error }) => (
				<NoteField
					name="reason"
					label="Alasan"
					error={error}
					value={text}
					onChange={setText}
				/>
			)}
		</OneField>
	);
}

interface FieldState {
	text: string;
	setText: (text: string) => void;
	error?: string;
}

interface OneFieldProps {
	title: string;
	description: string;
	/** The name that the API has for it. */
	field: string;
	button: string;
	/** What the User is told afterwards. */
	done: string;
	/** The code of what is wrong with what is typed. */
	problem: (text: string) => string | null;
	send: (text: string, signal: AbortSignal) => Promise<unknown>;
	/** The refusal that says it is so already, also after a lost answer. */
	settled: string;
	isAsSent: (text: string, now: StayDetail) => boolean;
	id: string;
	onClose: () => void;
	children: (field: FieldState) => ReactNode;
}

/** A dialog with one field, held while what it asks for is on its way. */
function OneField({
	open,
	title,
	description,
	...form
}: Readonly<OneFieldProps & { open: boolean }>) {
	const [pending, setPending] = useState(false);
	return (
		<Dialog
			open={open}
			onOpenChange={(next) => !next && !pending && leaveForm(form.onClose)}
		>
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md">
				<DialogHeader>
					<DialogTitle className="pr-8">{title}</DialogTitle>
					<DialogDescription>{description}</DialogDescription>
				</DialogHeader>
				<OneFieldForm {...form} pending={pending} setPending={setPending} />
			</DialogContent>
		</Dialog>
	);
}

function OneFieldForm({
	field,
	button,
	done,
	problem,
	send,
	settled,
	isAsSent,
	id,
	onClose,
	children,
	pending,
	setPending,
}: Readonly<
	Omit<OneFieldProps, "title" | "description"> & {
		pending: boolean;
		setPending: (pending: boolean) => void;
	}
>) {
	const client = useQueryClient();
	const [text, setText] = useState("");
	const [failure, setFailure] = useState<string | null>(null);
	const { form, errors, setErrors, setError, show } = useFormErrors();
	const guard = useUnsavedGuard(text, "");
	const save = useMutation({
		mutationFn: async () => {
			const signal = AbortSignal.timeout(TIMEOUT_MS);
			try {
				await send(text, signal);
			} catch (error) {
				if (errorCode(error) !== settled) throw error;
				if (!isAsSent(text, await getStay(id, { signal }))) throw error;
			}
		},
		// Offline it fails at once, instead of waiting without a word.
		networkMode: "always",
		gcTime: 0,
		onSettled: () => refreshPopulation(client),
	});

	async function run() {
		setPending(true);
		try {
			await save.mutateAsync();
		} catch (error) {
			// The fields take no focus while they are held.
			flushSync(() => setPending(false));
			const code =
				error instanceof ApiError ? fieldErrorsOf(error)[field] : undefined;
			show(code ? { [field]: code } : {}, () =>
				setFailure(code ? null : actionMessage(error)),
			);
			return;
		}
		toast.success(done);
		setPending(false);
		onClose();
	}

	function submit(event: FormEvent) {
		event.preventDefault();
		if (pending) return;
		setFailure(null);
		const wrong = problem(text);
		if (wrong) {
			show({ [field]: wrong });
			return;
		}
		setErrors({});
		void run();
	}

	return (
		<form
			ref={form}
			noValidate
			autoComplete="off"
			onSubmit={submit}
			onKeyDown={enterGoesOn}
			className="grid gap-4"
		>
			<div inert={pending}>
				{children({
					text,
					setText: (next) => {
						setText(next);
						setError(field, null);
					},
					error: errors[field],
				})}
			</div>
			{failure ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{failure}
				</p>
			) : null}
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={pending}
					onClick={() => leaveForm(onClose)}
				>
					Tutup
				</Button>
				<SaveButton pending={pending}>{button}</SaveButton>
			</DialogFooter>
			{guard}
		</form>
	);
}
