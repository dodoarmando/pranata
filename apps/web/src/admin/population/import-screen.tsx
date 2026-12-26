import { useMutation, useQueryClient } from "@tanstack/react-query";
import { TriangleAlertIcon } from "lucide-react";
import { type ReactNode, useId } from "react";
import { toast } from "sonner";
import { errorMessage } from "@/admin/government/error-message";
import { refreshPopulation } from "@/admin/population/forget";
import { ImportResult } from "@/admin/population/import-report";
import {
	beginImport,
	choicesOf,
	chooseFile,
	type ImportState,
	importState,
	leftToType,
	useImportState,
} from "@/admin/population/import-store";
import { ImportWords } from "@/admin/population/import-words";
import { ApiError } from "@/api/fetcher";
import type { ImportForm, ImportReport } from "@/api/generated/model";
import { checkImport, takeImport } from "@/api/generated/population/population";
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

function refuse(code: string): void {
	beginImport("check").fail({ text: messageFor(code), again: false });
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

	async function request(kind: "check" | "take") {
		const now = importState();
		if (!now.file) return;
		const choices = JSON.stringify(choicesOf(now));
		const { finish, fail } = beginImport(kind);
		try {
			const report = await send.mutateAsync({
				kind,
				form: { file: now.file, choices },
			});
			if (finish(report) && kind === "take") {
				toast.success(`${formatCount(report.ready)} keluarga sudah diambil.`);
			}
		} catch (error) {
			const lost = kind === "take" ? TAKE_LOST : messageFor("connection_lost");
			const answered = error instanceof ApiError;
			fail({
				text: answered ? errorMessage(error) : lost,
				// Below that the API has read the request and will not have it.
				again: !answered || error.status >= 500,
			});
		}
		if (kind === "take") refreshPopulation(client);
	}

	async function choose([file]: File[]) {
		if (!file) return;
		if (file.size > FILE_BYTES_MAX) {
			chooseFile(file);
			refuse("file_too_large");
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
			refuse("file_unreadable");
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
	const { file, report, words, pending, failure } = now;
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
					description="Kata-kata ini ditulis lain di berkas. Pilih artinya, lalu tekan Periksa lagi."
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
		</>
	);
}

// The counts are far down when the file has many words of its own.
function statusOf(now: ImportState): string | null {
	const { report, pending } = now;
	if (pending === "check") {
		return "Memeriksa berkas… Berkas dengan ribuan orang bisa makan waktu sampai satu menit.";
	}
	if (pending === "take") return "Mengambil keluarga dari berkas…";
	return report
		? `Selesai diperiksa: ${formatCount(report.ready)} keluarga siap diambil, ${formatCount(leftToType(now).length)} perlu diketik.`
		: null;
}

function Failure({ children }: Readonly<{ children: ReactNode }>) {
	return (
		<p role="alert" className="text-sm/relaxed text-destructive">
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
