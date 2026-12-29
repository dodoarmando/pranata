import { type FormEvent, useState } from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { NoteField, TextField } from "@/admin/population/change-fields";
import { useToday } from "@/admin/population/facts";
import { sent } from "@/admin/population/month-change";
import {
	monthName,
	monthPath,
	sentDateProblem,
} from "@/admin/population/months";
import {
	enterGoesOn,
	fieldErrorsOf,
	useFormErrors,
} from "@/admin/population/use-form-errors";
import {
	useMonthChange,
	useMonthChanging,
} from "@/admin/population/use-month-change";
import { useSudo } from "@/admin/sudo";
import { SudoCancelled } from "@/admin/sudo-retry";
import { leaveForm, useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError } from "@/api/fetcher";
import type { MonthDetail, SendInput } from "@/api/generated/model";
import { sendMonth } from "@/api/generated/population/population";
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

interface SendProps {
	detail: MonthDetail;
	onClose: () => void;
	/** It is not the month that was looked at, so nothing was sent. */
	onChanged: () => void;
}

/** Marks the month as reported to the district, for good (D-82). */
export function SendDialog({
	open,
	...props
}: Readonly<SendProps & { open: boolean }>) {
	const busy = useMonthChanging();
	return (
		<Dialog
			open={open}
			onOpenChange={(next) => !next && !busy && leaveForm(props.onClose)}
		>
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md">
				<SendForm {...props} />
			</DialogContent>
		</Dialog>
	);
}

export function SendForm({ detail, onClose, onChanged }: Readonly<SendProps>) {
	// The month as it was when the dialog opened: what the User reported.
	const [shown] = useState(detail);
	const { month } = shown.line;
	const name = monthName(month);
	const today = useToday();
	const sudo = useSudo();
	const [date, setDate] = useState("");
	const [note, setNote] = useState("");
	const [pending, setPending] = useState(false);
	const [failure, setFailure] = useState<string | null>(null);
	const { form, errors, setErrors, setError, show } = useFormErrors();
	const guard = useUnsavedGuard([date, note], "");
	const send = useMonthChange({
		month,
		change: (input: SendInput, read) =>
			sent(
				{
					send: () =>
						sudo(() =>
							sendMonth(monthPath(month), input, {
								signal: AbortSignal.timeout(TIMEOUT_MS),
							}),
						),
					read,
				},
				input,
			),
		onOutcome: (outcome) => {
			onClose();
			if (outcome === "changed") onChanged();
			else if (outcome === "already") {
				toast.warning(
					`${name} sudah ditandai terkirim oleh orang lain. Periksa tanggal dan catatannya.`,
				);
			} else toast.success(`${name} sudah ditandai terkirim.`);
		},
	});

	function report(error: unknown) {
		// A User who closes the password dialog changed their mind.
		if (error instanceof SudoCancelled) return;
		const wrong = error instanceof ApiError ? fieldErrorsOf(error) : {};
		if (error instanceof ApiError && error.code === "sent_date_invalid") {
			wrong.sent_on = error.code;
		}
		show(wrong, () =>
			setFailure(wrong.sent_on || wrong.note ? null : actionMessage(error)),
		);
	}

	async function save(input: SendInput) {
		setPending(true);
		try {
			await send.mutateAsync(input);
		} catch (error) {
			// The fields take no focus while they are held.
			flushSync(() => setPending(false));
			report(error);
		}
	}

	function submit(event: FormEvent) {
		event.preventDefault();
		if (pending) return;
		setFailure(null);
		const sent_on = parseTypedDate(date);
		const problem = sentDateProblem(date, month, today);
		if (problem || !sent_on) {
			show({ sent_on: problem ?? "required" });
			return;
		}
		setErrors({});
		void save({
			sent_on,
			// There, as only a closed month offers this.
			closed_at: shown.closed_at ?? "",
			note: note.trim() || null,
		});
	}

	return (
		<form
			ref={form}
			noValidate
			autoComplete="off"
			className="grid gap-4"
			onSubmit={submit}
			onKeyDown={enterGoesOn}
		>
			<DialogHeader>
				<DialogTitle className="pr-8">Tandai {name} terkirim?</DialogTitle>
				<DialogDescription>
					Untuk laporan yang sudah ditandatangani dan dikirim ke kecamatan.
					Setelah ditandai, bulan ini tidak dapat dibuka atau diubah lagi, juga
					kalau ada yang keliru. Angka penduduk bulan ini lalu tampil di situs
					desa.
				</DialogDescription>
			</DialogHeader>
			<div inert={pending} className="grid gap-4">
				<TextField
					name="sent_on"
					label="Tanggal dikirim"
					error={errors.sent_on}
					inputMode="numeric"
					placeholder="hh-bb-tttt"
					className="tabular-nums sm:w-40"
					value={date}
					onChange={(text) => {
						setDate(text);
						setError("sent_on", null);
					}}
					onBlur={() => {
						const day = parseTypedDate(date);
						if (day) setDate(formatTypedDate(day));
					}}
				/>
				<NoteField
					name="note"
					label="Catatan (boleh kosong)"
					help="Misalnya nomor surat pengantar. Jangan tulis nama warga, NIK, atau nomor KK."
					error={errors.note}
					value={note}
					onChange={(text) => {
						setNote(text);
						setError("note", null);
					}}
				/>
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
					Batal
				</Button>
				<Button type="submit" disabled={pending}>
					{pending ? "Menandai…" : "Tandai terkirim"}
				</Button>
			</DialogFooter>
			{guard}
		</form>
	);
}
