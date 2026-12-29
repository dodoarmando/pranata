import { useMutation, useQueryClient } from "@tanstack/react-query";
import { TriangleAlertIcon } from "lucide-react";
import { type ReactNode, useEffect, useId, useRef } from "react";
import { toast } from "sonner";
import { errorMessage } from "@/admin/government/error-message";
import { refreshPopulation } from "@/admin/population/forget";
import { ImportResult } from "@/admin/population/import-report";
import {
	beginImport,
	choicesOf,
	chooseFile,
	type ImportFailure,
	type ImportState,
	importState,
	leftToType,
	useImportState,
	type Word,
} from "@/admin/population/import-store";
import { ImportWords } from "@/admin/population/import-words";
import { useHoldsUnsaved, useLeaveQuestion } from "@/admin/unsaved-guard";
import { ApiError } from "@/api/fetcher";
import type { ImportForm, ImportReport } from "@/api/generated/model";
import {
	checkImport,
	takeImport,
	useGetPopulationStatus,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { FilePicker } from "@/components/ui/file-picker";
import { messageFor } from "@/lib/errors";
import { formatCount } from "@/lib/format-count";

const FILE_BYTES_MAX = 10 * 1024 * 1024;
const FILE_TYPES =
	".xls,.xlsx,.xlsm,application/vnd.ms-excel,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
// The API waits a minute for its turn and reads for up to a minute; the rest is
// for a large file on a slow line.
const TIMEOUT_MS = 5 * 60_000;
const TAKE_LOST =
	"Koneksi terputus sebelum ada jawaban. Tekan Ambil sekali lagi: keluarga yang sudah tercatat tidak akan tercatat dua kali.";

const CHECK_LOST = "Koneksi terputus, jadi berkas belum diperiksa. Coba lagi.";
const TOO_LARGE =
	"Berkas ini lebih besar dari 10 MB. Gunakan berkas asli dari aplikasinya, tanpa diubah.";
const CHOICE_GONE =
	"Ada pilihan di Cocokkan yang sudah tidak berlaku. Pilih lagi, lalu tekan Periksa lagi.";

function refuse(text: string): void {
	beginImport("check").fail({ text, again: false });
}

function failureOf(kind: "check" | "take", error: unknown): ImportFailure {
	const answer = error instanceof ApiError ? error : null;
	// Without a word from the API itself nobody knows how far it came.
	if (!answer || (answer.status >= 500 && !answer.problem)) {
		return kind === "take"
			? { text: TAKE_LOST, again: true, lost: true }
			: { text: CHECK_LOST, again: true };
	}
	let text = errorMessage(answer);
	if (answer.messageCode === "file_too_large") text = TOO_LARGE;
	if (answer.problem?.errors?.[0]?.field === "choices") text = CHOICE_GONE;
	// Below 500 the API has read the request and will not have it.
	return { text, again: answer.status >= 500 };
}

/** Sends the chosen file. The answers go to the store, whatever is on screen. */
function useImportRequests() {
	const client = useQueryClient();
	// Offline both fail at once. By default they would wait and be sent later.
	const send = useMutation({
		mutationFn: ({
			kind,
			form,
		}: {
			kind: "check" | "take";
			form: ImportForm;
		}): Promise<ImportReport> => {
			const signal = AbortSignal.timeout(TIMEOUT_MS);
			return kind === "take"
				? takeImport(form, { signal })
				: checkImport(form, { signal });
		},
		networkMode: "always",
		gcTime: 0,
	});

	// On another screen the User would not learn how it ended.
	const mounted = useRef(true);
	useEffect(() => {
		mounted.current = true;
		return () => {
			mounted.current = false;
		};
	}, []);

	async function request(kind: "check" | "take", isQuiet = false) {
		const now = importState();
		// One at a time: of two take-overs the first answer, which says what was
		// taken, would be dropped.
		if (!now.file || now.pending) return;
		const choices = JSON.stringify(choicesOf(now));
		const { finish, fail } = beginImport(kind);
		let isTaken = false;
		try {
			const report = await send.mutateAsync({
				kind,
				form: { file: now.file, choices },
			});
			isTaken = finish(report) && kind === "take";
			if (isTaken && !mounted.current) {
				toast.success(`${formatCount(report.ready)} keluarga sudah diambil.`);
			}
		} catch (error) {
			fail(isQuiet ? null : failureOf(kind, error));
		}
		if (kind === "take") refreshPopulation(client);
		// The answer still has the words of everyone who was taken.
		if (isTaken) await request("check", true);
	}

	async function choose([file]: File[]) {
		if (!file) return;
		if (file.size > FILE_BYTES_MAX) {
			chooseFile(file);
			refuse(TOO_LARGE);
			return;
		}
		try {
			// The API would only say that a file is required.
			if (file.size === 0) throw new Error("empty file");
			// A copy: the browser refuses to send a file that was saved again since
			// it was chosen, and staff open it in Excel to find a row.
			chooseFile(new File([await file.arrayBuffer()], file.name));
		} catch {
			chooseFile(file);
			refuse(messageFor("file_unreadable"));
			return;
		}
		await request("check");
	}

	return {
		choose: (files: File[]) => void choose(files),
		check: () => void request("check"),
		take: () => void request("take"),
	};
}

/** Takes the Village over from a spreadsheet, in three steps (D-79). */
export function ImportSteps() {
	const now = useImportState();
	const { choose, check, take } = useImportRequests();
	const { file, report, taken, pending, failure } = now;
	const words = now.words.filter(({ hidden }) => !hidden);
	useHoldsUnsaved(now.chosen);
	// The choices are still there when the User comes back, unless the data was
	// locked meanwhile.
	const isLocked = useGetPopulationStatus().data?.locked === true;
	const question = useLeaveQuestion(now.chosen && isLocked);
	return (
		<>
			<Step number={1} title="Pilih berkas">
				{report ? null : <Sources />}
				<div className="flex flex-wrap items-center gap-x-4 gap-y-2">
					<FilePicker
						accept={FILE_TYPES}
						variant={file ? "outline" : "default"}
						disabled={pending !== null}
						onFiles={choose}
					>
						{file ? "Ganti berkas" : "Pilih berkas"}
					</FilePicker>
					{file ? (
						<span className="min-w-0 text-sm wrap-anywhere">{file.name}</span>
					) : (
						<span className="text-sm text-muted-foreground">
							Berkas Excel, paling besar 10 MB
						</span>
					)}
				</div>
				<p
					role="status"
					className="text-sm/relaxed text-muted-foreground empty:hidden"
				>
					{statusOf(now)}
				</p>
				{report || !failure ? null : (
					<div className="flex flex-wrap items-center gap-x-4 gap-y-2">
						<Failure>{failure.text}</Failure>
						{failure.again ? (
							<Button type="button" variant="outline" size="sm" onClick={check}>
								Periksa lagi
							</Button>
						) : null}
					</div>
				)}
			</Step>
			{report && words.length > 0 ? (
				<Step
					number={2}
					title="Cocokkan"
					description={toMatch(words, taken !== null)}
				>
					<ImportWords now={now} onCheck={check} />
				</Step>
			) : null}
			{report ? (
				<Step number={words.length > 0 ? 3 : 2} title="Hasil">
					{failure ? <Failure>{failure.text}</Failure> : null}
					<ImportResult
						now={now}
						report={report}
						onCheck={check}
						onTake={take}
					/>
				</Step>
			) : null}
			{question}
		</>
	);
}

function toMatch(words: readonly Word[], someTaken: boolean): string {
	// A file without Hamlets asks for them, which are no words of its own.
	const isAsked = words.every(({ names_rw }) => names_rw);
	const why = isAsked
		? "Ada yang tidak disebut di berkas."
		: "Pranata belum mengenal kata-kata ini.";
	const what = someTaken
		? "Pilihan Anda hanya berlaku untuk keluarga yang belum diambil."
		: `${isAsked ? "Pilih" : "Pilih artinya"}, lalu tekan Periksa lagi.`;
	return `${why} ${what}`;
}

// The counts are far down when the file has many words of its own.
function statusOf(now: ImportState): string | null {
	const { report, pending, failure } = now;
	if (pending === "check") {
		return "Memeriksa berkas… Berkas dengan ribuan orang bisa makan waktu sampai satu menit.";
	}
	if (pending === "take") return "Mengambil keluarga dari berkas…";
	return report && !failure
		? `Selesai diperiksa: ${formatCount(report.ready)} keluarga siap diambil, ${formatCount(leftToType(now).length)} perlu diketik.`
		: null;
}

function Failure({ children }: Readonly<{ children: ReactNode }>) {
	const text = useRef<HTMLParagraphElement>(null);
	// The button that was pressed may stand a screen away.
	useEffect(() => {
		// Newer browsers answer with a promise, which is no clean-up.
		void text.current?.scrollIntoView({ block: "nearest" });
	}, []);
	return (
		<p
			ref={text}
			role="alert"
			className="scroll-my-24 text-sm/relaxed text-destructive"
		>
			{children}
		</p>
	);
}

function Step({
	number,
	title,
	description,
	children,
}: Readonly<{
	number: number;
	title: string;
	description?: string;
	children: ReactNode;
}>) {
	const id = useId();
	return (
		<section aria-labelledby={id} className="grid gap-4 border-t pt-5">
			<div className="grid gap-1">
				<h2 id={id} className="text-lg font-semibold">
					{number}. {title}
				</h2>
				{description ? (
					<p className="max-w-prose text-sm/relaxed text-muted-foreground">
						{description}
					</p>
				) : null}
			</div>
			{children}
		</section>
	);
}

// Where a file comes from. The names on Prodeskel's screen are those of its own
// handbook.
function Sources() {
	return (
		<div className="grid gap-4 text-sm/relaxed">
			<div className="grid gap-4 lg:grid-cols-3">
				<Source name="Prodeskel" file="Daftar KK dan Anggota Keluarga (.xls)">
					<ol className="ml-4 grid list-decimal gap-1">
						<li>
							Masuk ke Prodeskel. Buka menu <strong>DDK</strong>, lalu{" "}
							<strong>KK dan Anggota Keluarga</strong>.
						</li>
						<li>
							Tekan <strong>XLS</strong> dan tunggu sampai muncul tulisan “File
							berhasil dibuat”.
						</li>
						<li>
							Tekan <strong>Download</strong>, lalu pilih berkas itu di sini.
						</li>
					</ol>
				</Source>
				<Source name="OpenSID" file="Data penduduk (.xlsx)">
					<p>Pakai berkas hasil ekspor data penduduk dari OpenSID desa.</p>
				</Source>
				<Source name="SIAK" file="Daftar penduduk (.xls)">
					<p>
						Minta kepada Dinas Dukcapil kabupaten atau kota, satu baris untuk
						setiap orang.
					</p>
				</Source>
			</div>
			<p className="flex items-start gap-2 rounded-lg bg-warning-tint px-4 py-3 text-warning">
				<TriangleAlertIcon
					aria-hidden="true"
					className="mt-0.5 size-4 shrink-0"
				/>
				Jangan buka lalu simpan ulang di Excel: digit terakhir NIK bisa hilang.
			</p>
		</div>
	);
}

function Source({
	name,
	file,
	children,
}: Readonly<{ name: string; file: string; children: ReactNode }>) {
	return (
		<div className="grid content-start gap-2 rounded-lg border bg-card p-4">
			<div>
				<h3 className="font-semibold">{name}</h3>
				<p className="text-muted-foreground">{file}</p>
			</div>
			{children}
		</div>
	);
}
