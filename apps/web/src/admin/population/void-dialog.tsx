import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { SaveButton } from "@/admin/page";
import { ListField } from "@/admin/population/change-fields";
import { ChangeLink } from "@/admin/population/change-form";
import { PlaceName } from "@/admin/population/facts";
import type { FieldErrors } from "@/admin/population/family-draft";
import { refreshPopulation } from "@/admin/population/forget";
import { WithLists } from "@/admin/population/lists";
import { useCanRecord } from "@/admin/population/use-can-change";
import {
	enterGoesOn,
	fieldErrorsOf,
	useFormErrors,
} from "@/admin/population/use-form-errors";
import {
	type Answers,
	type Asked,
	answerField,
	askedOf,
	relationshipProblems,
	sameReason,
} from "@/admin/population/void-draft";
import { leaveForm, useUnsavedGuard } from "@/admin/unsaved-guard";
import { ApiError, errorCode } from "@/api/fetcher";
import type { ChangeDetail, Relationship } from "@/api/generated/model";
import {
	getChange,
	getFamily,
	useGetChange,
	voidChange,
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
import {
	Field,
	FieldDescription,
	FieldError,
	FieldLabel,
} from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import { messageFor } from "@/lib/errors";

const TIMEOUT_MS = 30_000;
const REASON_MAX = 500;

/** "Batalkan catatan", for a change that still stands. */
export function VoidAction({ id }: Readonly<{ id: string }>) {
	const { data } = useGetChange(id);
	const canRecord = useCanRecord();
	const [asking, setAsking] = useState(false);
	const close = () => setAsking(false);
	return (
		<>
			{data && !data.voided && canRecord ? (
				<Button type="button" variant="outline" onClick={() => setAsking(true)}>
					Batalkan catatan
				</Button>
			) : null}
			{/* Also when somebody else has voided it by now: it says so. */}
			<Dialog open={asking} onOpenChange={(open) => !open && leaveForm(close)}>
				<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md">
					<DialogHeader>
						<DialogTitle className="pr-8">Batalkan catatan ini?</DialogTitle>
						<DialogDescription>
							Untuk catatan yang keliru. Yang diubahnya kembali seperti
							sebelumnya. Catatannya tetap terlihat, dengan alasan ini.
							Pembatalan tidak dapat ditarik kembali.
						</DialogDescription>
					</DialogHeader>
					{data ? <VoidForm change={data} onClose={close} /> : null}
				</DialogContent>
			</Dialog>
		</>
	);
}

interface Refused {
	why: string;
	/** The change that has to be voided first. */
	newer?: string | null;
}

function VoidForm({
	change,
	onClose,
}: Readonly<{ change: ChangeDetail; onClose: () => void }>) {
	const client = useQueryClient();
	const [reason, setReason] = useState("");
	const [asked, setAsked] = useState<readonly Asked[]>([]);
	const [answers, setAnswers] = useState<Answers>({});
	const [pending, setPending] = useState(false);
	const [refused, setRefused] = useState<Refused | null>(null);
	const { form, errors, setErrors, setError, show } = useFormErrors();
	const guard = useUnsavedGuard([reason, answers], "");
	const mounted = useRef(true);
	useEffect(() => {
		mounted.current = true;
		return () => {
			mounted.current = false;
		};
	}, []);

	const send = useMutation({
		/**
		 * Whom it asks about, when it cannot be done without an answer. They can
		 * have "moved" by the time their Families are read.
		 */
		mutationFn: async (): Promise<"voided" | "moved" | Asked[]> => {
			const signal = AbortSignal.timeout(TIMEOUT_MS);
			const relationships = asked
				.flatMap(({ people }) => people)
				.map(({ id }) => ({
					resident: id,
					relationship: answers[id] as Relationship,
				}));
			try {
				await voidChange(change.id, { reason, relationships }, { signal });
				return "voided";
			} catch (error) {
				if (errorCode(error) === "already_voided") {
					// The answer to an earlier press may have been lost.
					const { voided } = await getChange(change.id, { signal });
					if (voided && sameReason(reason, voided.reason)) return "voided";
				}
				if (
					errorCode(error) !== "relationships_needed" ||
					!(error instanceof ApiError)
				) {
					throw error;
				}
				const about = error.problem?.about;
				const families = await Promise.all(
					(about?.family_ids ?? []).map((id) => getFamily(id, { signal })),
				);
				return askedOf(change, families, about?.resident_ids ?? []) ?? "moved";
			}
		},
		networkMode: "always",
		gcTime: 0,
	});

	function refuse(wrong: FieldErrors, why: Refused | null, also?: () => void) {
		show(wrong, () => {
			setRefused(why);
			also?.();
		});
	}

	function report(error: unknown) {
		if (!(error instanceof ApiError)) {
			refuse({}, { why: messageFor("connection_lost") });
			return;
		}
		const wrong = fieldErrorsOf(error);
		if (wrong.reason) {
			refuse(wrong, null);
			return;
		}
		// Nobody has to be asked any more, so the next press sends no answers.
		if (wrong.relationships) {
			refuse(
				{},
				{ why: "Susunan keluarganya baru saja berubah. Coba lagi." },
				() => setAsked([]),
			);
			return;
		}
		const [field] = Object.values(wrong);
		refuse(
			{},
			{
				why:
					wrong.members === "too_many_items"
						? messageFor("too_many_members")
						: field
							? messageFor(field)
							: actionMessage(error),
				newer: error.problem?.about?.change_id,
			},
		);
		// Somebody else voided it: the page behind says why.
		if (error.code === "already_voided") refreshPopulation(client);
	}

	async function save() {
		setPending(true);
		setRefused(null);
		let outcome: Awaited<ReturnType<typeof send.mutateAsync>>;
		try {
			outcome = await send.mutateAsync();
		} catch (error) {
			// The fields take no focus while they are held.
			flushSync(() => setPending(false));
			if (mounted.current) report(error);
			return;
		}
		if (outcome === "moved") {
			flushSync(() => setPending(false));
			refuse(
				{},
				{
					why: "Susunan keluarganya baru saja berubah. Buka lagi halaman ini, lalu coba lagi.",
				},
				() => setAsked([]),
			);
			return;
		}
		if (outcome !== "voided") {
			if (!mounted.current) return;
			const people = outcome.flatMap((family) => family.people);
			flushSync(() => {
				setPending(false);
				setAsked(outcome);
			});
			const first = form.current?.elements.namedItem(
				answerField(people[0]?.id ?? ""),
			);
			if (first instanceof HTMLElement) first.focus();
			return;
		}
		// It stays held, as the dialog takes a moment to close.
		toast.success("Catatan dibatalkan.");
		refreshPopulation(client);
		if (mounted.current) onClose();
	}

	function submit(event: FormEvent) {
		event.preventDefault();
		event.stopPropagation();
		if (pending) return;
		const wrong = {
			...(reason.trim() ? {} : { reason: "required" }),
			...relationshipProblems(asked, answers),
		};
		if (Object.keys(wrong).length > 0) {
			refuse(wrong, null);
			return;
		}
		setErrors({});
		void save();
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
			{refused ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{refused.why}
					{refused.newer ? (
						<>
							{" "}
							<ChangeLink id={refused.newer}>Lihat catatan itu</ChangeLink>
						</>
					) : null}
				</p>
			) : null}
			<div inert={pending} className="grid gap-4">
				<Field data-invalid={errors.reason ? true : undefined}>
					<FieldLabel htmlFor="reason">Alasan</FieldLabel>
					<Textarea
						id="reason"
						name="reason"
						maxLength={REASON_MAX}
						value={reason}
						aria-invalid={errors.reason ? true : undefined}
						aria-describedby={
							errors.reason ? "reason-pesan reason-bantuan" : "reason-bantuan"
						}
						onChange={(event) => {
							setReason(event.target.value);
							setError("reason", null);
						}}
					/>
					{errors.reason ? (
						<FieldError id="reason-pesan">
							{messageFor(errors.reason)}
						</FieldError>
					) : null}
					<FieldDescription id="reason-bantuan">
						Jangan tulis NIK atau nomor KK di sini.
					</FieldDescription>
				</Field>
				{asked.map((one) => (
					<Relationships
						key={one.family.id}
						asked={one}
						answers={answers}
						errors={errors}
						onAnswer={(id, relationship) => {
							setAnswers({ ...answers, [id]: relationship });
							// One head too many or too few is said at one of them.
							for (const person of one.people) {
								setError(answerField(person.id), null);
							}
						}}
					/>
				))}
			</div>
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={pending}
					onClick={() => leaveForm(onClose)}
				>
					Tutup
				</Button>
				<SaveButton pending={pending}>Batalkan catatan</SaveButton>
			</DialogFooter>
			{guard}
		</form>
	);
}

/** What everyone in a Family is once the change is voided, one of them the head. */
function Relationships({
	asked: { family, people },
	answers,
	errors,
	onAnswer,
}: Readonly<{
	asked: Asked;
	answers: Answers;
	errors: FieldErrors;
	onAnswer: (id: string, relationship: Relationship | "") => void;
}>) {
	return (
		<fieldset className="grid gap-4">
			<legend className="mb-3 text-sm/relaxed">
				Setelah dibatalkan, keluarga di{" "}
				{family.address ? `${family.address}, ` : null}
				<PlaceName place={family.place} /> harus punya satu Kepala Keluarga. Isi
				hubungan setiap anggotanya.
			</legend>
			<WithLists>
				{({ relationship }) =>
					people.map(({ id, name }) => (
						<ListField
							key={id}
							name={answerField(id)}
							label={`Hubungan ${name}`}
							none="Pilih hubungan"
							value={answers[id] ?? ""}
							error={errors[answerField(id)]}
							options={relationship}
							onChange={(value) => onAnswer(id, value as Relationship | "")}
						/>
					))
				}
			</WithLists>
		</fieldset>
	);
}
