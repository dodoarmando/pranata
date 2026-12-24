import { useQueryClient } from "@tanstack/react-query";
import {
	createFileRoute,
	useRouteContext,
	useRouter,
} from "@tanstack/react-router";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { useDocumentTitle } from "@/admin/document-title";
import { useLogout } from "@/api/generated/auth/auth";
import type { VillageCodeLookup } from "@/api/generated/model";
import {
	useCompleteSetup,
	useLookupVillageCode,
} from "@/api/generated/setup/setup";
import { AuthShell } from "@/components/auth-shell";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { setCsrfToken } from "@/lib/csrf";
import { messageFor } from "@/lib/errors";
import { clearUserDrafts } from "@/lib/local-draft";
import { can } from "@/lib/permissions";
import { cn } from "@/lib/utils";

export const Route = createFileRoute("/admin/siapkan")({
	component: SetupPage,
});

const DEFAULT_TERM = "Dusun";
const TERM_SUGGESTIONS = ["Dusun", "Banjar", "Jorong", "Lingkungan", "Kampung"];
const TERM_MAX = 20;
const STEP_HEADINGS = {
	1: "langkah-kode",
	2: "langkah-wilayah",
	3: "langkah-selesai",
} as const;
const ZONES: Record<string, string> = {
	"Asia/Jakarta": "WIB",
	"Asia/Makassar": "WITA",
	"Asia/Jayapura": "WIT",
};

function zoneLabel(timeZone: string): string {
	return ZONES[timeZone] ?? timeZone;
}

function SetupPage() {
	useDocumentTitle("Siapkan desa");
	const { session } = useRouteContext({ from: "/admin" });
	return (
		<AuthShell title="Siapkan desa" subtitle="Penyiapan awal situs desa">
			{can(session, "village.manage") ? <Wizard /> : <NotAllowed />}
		</AuthShell>
	);
}

function NotAllowed() {
	return (
		<p role="alert" className="text-sm/relaxed">
			Desa belum disiapkan. Minta Administrator menyelesaikan penyiapan.
		</p>
	);
}

function Wizard() {
	const { session } = useRouteContext({ from: "/admin" });
	const router = useRouter();
	const [step, setStep] = useState<1 | 2 | 3>(1);
	const [code, setCode] = useState("");
	// The code last sent to the lookup; null until "Periksa" is pressed.
	const [checked, setChecked] = useState<string | null>(null);
	const [term, setTerm] = useState(DEFAULT_TERM);
	const [hasRw, setHasRw] = useState(true);

	const lookup = useLookupVillageCode(checked ?? "", {
		query: { enabled: checked !== null },
	});
	const village = checked !== null ? lookup.data : undefined;

	const setup = useCompleteSetup({
		mutation: {
			onSuccess: () => finish(),
			onError: (error) => {
				// Someone else finished first: the dashboard is the right place.
				if (error.code === "setup_completed") finish(false);
			},
		},
	});

	async function finish(announce = true) {
		await router.navigate({ to: "/admin" });
		if (announce) toast.success("Desa siap. Lengkapi pengaturan desa.");
	}

	const termValue = term.trim();

	const queryClient = useQueryClient();
	const logout = useLogout({
		mutation: {
			onSuccess: () => {
				if (session) clearUserDrafts(session.user.id);
				setCsrfToken(null);
				queryClient.clear();
				void router.navigate({ to: "/masuk", search: {} });
			},
			onError: (error) => toast.error(messageFor(error.messageCode)),
		},
	});

	// A new step starts at its heading, so a screen reader announces it.
	const firstRender = useRef(true);
	useEffect(() => {
		if (firstRender.current) {
			firstRender.current = false;
			return;
		}
		document.getElementById(STEP_HEADINGS[step])?.focus();
	}, [step]);

	return (
		<div className="flex flex-col gap-4">
			<div className="grid gap-2">
				<p className="text-sm text-muted-foreground">Langkah {step} dari 3</p>
				<div aria-hidden="true" className="grid grid-cols-3 gap-1">
					{([1, 2, 3] as const).map((n) => (
						<span
							key={n}
							className={cn("h-1", n <= step ? "bg-primary" : "bg-border")}
						/>
					))}
				</div>
			</div>
			{step === 1 ? (
				<CodeStep
					code={code}
					onCode={(value) => {
						setCode(value);
						setChecked(null);
					}}
					onCheck={() => {
						const next = code.trim();
						// The same code again: the query key does not change, so ask anew.
						if (checked === next) void lookup.refetch();
						else setChecked(next);
					}}
					pending={checked !== null && lookup.isFetching}
					error={
						checked !== null && lookup.isError
							? messageFor(lookup.error.messageCode)
							: null
					}
					village={village}
					onChange={() => setChecked(null)}
					onNext={() => setStep(2)}
				/>
			) : null}
			{step === 2 ? (
				<AreaStep
					term={term}
					onTerm={setTerm}
					hasRw={hasRw}
					onHasRw={setHasRw}
					valid={termValue.length > 0 && termValue.length <= TERM_MAX}
					onBack={() => setStep(1)}
					onNext={() => setStep(3)}
				/>
			) : null}
			{step === 3 && village ? (
				<SummaryStep
					village={village}
					term={termValue}
					hasRw={hasRw}
					pending={setup.isPending}
					error={
						setup.error && setup.error.code !== "setup_completed"
							? messageFor(setup.error.messageCode)
							: null
					}
					onBack={() => setStep(2)}
					onSubmit={() =>
						setup.mutate({
							data: {
								code: village.code,
								hamlet_term: termValue,
								region_has_rw: hasRw,
							},
						})
					}
				/>
			) : null}
			<Button
				type="button"
				variant="ghost"
				size="sm"
				className="-ml-2.5 self-start"
				disabled={logout.isPending}
				onClick={() => logout.mutate()}
			>
				Keluar
			</Button>
		</div>
	);
}

function CodeStep({
	code,
	onCode,
	onCheck,
	pending,
	error,
	village,
	onChange,
	onNext,
}: Readonly<{
	code: string;
	onCode: (value: string) => void;
	onCheck: () => void;
	pending: boolean;
	error: string | null;
	village: VillageCodeLookup | undefined;
	onChange: () => void;
	onNext: () => void;
}>) {
	function onSubmit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		if (code.trim()) onCheck();
	}

	if (village) {
		return (
			<section aria-labelledby="langkah-kode" className="flex flex-col gap-4">
				<h2
					id="langkah-kode"
					tabIndex={-1}
					className="text-base font-medium outline-none"
				>
					Kode desa
				</h2>
				<div className="flex flex-col gap-1 border p-4">
					<p className="font-medium">Desa {village.village}</p>
					<p className="text-sm/relaxed">
						Kec. {village.district}, {village.regency}, {village.province}
					</p>
					<p className="text-sm/relaxed text-muted-foreground">
						{zoneLabel(village.time_zone)}
					</p>
				</div>
				<p className="text-sm/relaxed text-muted-foreground">
					Bukan desa Anda? Periksa kembali kodenya.
				</p>
				<div className="flex gap-2">
					<Button type="button" variant="outline" onClick={onChange}>
						Ubah kode
					</Button>
					<Button type="button" className="flex-1" onClick={onNext}>
						Lanjut
					</Button>
				</div>
			</section>
		);
	}

	return (
		<form onSubmit={onSubmit} noValidate className="flex flex-col gap-4">
			<h2
				id="langkah-kode"
				tabIndex={-1}
				className="text-base font-medium outline-none"
			>
				Kode desa
			</h2>
			<div className="flex flex-col gap-2">
				<Label htmlFor="kode-desa">Kode desa</Label>
				<Input
					id="kode-desa"
					name="code"
					inputMode="numeric"
					autoComplete="off"
					aria-describedby="kode-desa-hint"
					value={code}
					onChange={(event) => onCode(event.target.value)}
				/>
				<p
					id="kode-desa-hint"
					className="text-sm/relaxed text-muted-foreground"
				>
					10 angka dari Kemendagri, dengan atau tanpa titik.
				</p>
			</div>
			{error ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{error}
				</p>
			) : null}
			<Button type="submit" size="lg" disabled={pending || !code.trim()}>
				{pending ? "Memeriksa…" : "Periksa"}
			</Button>
		</form>
	);
}

function AreaStep({
	term,
	onTerm,
	hasRw,
	onHasRw,
	valid,
	onBack,
	onNext,
}: Readonly<{
	term: string;
	onTerm: (value: string) => void;
	hasRw: boolean;
	onHasRw: (value: boolean) => void;
	valid: boolean;
	onBack: () => void;
	onNext: () => void;
}>) {
	return (
		<section aria-labelledby="langkah-wilayah" className="flex flex-col gap-4">
			<h2
				id="langkah-wilayah"
				tabIndex={-1}
				className="text-base font-medium outline-none"
			>
				Wilayah
			</h2>
			<div className="flex flex-col gap-2">
				<Label htmlFor="sebutan">Sebutan wilayah di bawah desa</Label>
				<Input
					id="sebutan"
					name="hamlet_term"
					maxLength={TERM_MAX}
					autoComplete="off"
					value={term}
					onChange={(event) => onTerm(event.target.value)}
				/>
				<div className="flex flex-wrap gap-2">
					{TERM_SUGGESTIONS.map((suggestion) => (
						<Button
							key={suggestion}
							type="button"
							variant="outline"
							size="sm"
							onClick={() => onTerm(suggestion)}
						>
							{suggestion}
						</Button>
					))}
				</div>
			</div>
			<div className="flex flex-col gap-1">
				<Label className="gap-2 font-normal">
					<Checkbox
						checked={hasRw}
						aria-describedby="rw-hint"
						onCheckedChange={(checked) => onHasRw(checked === true)}
					/>
					Desa memakai RW
				</Label>
				<p id="rw-hint" className="text-sm/relaxed text-muted-foreground">
					Bila tidak, RT langsung berada di bawah {term.trim() || "wilayah"}.
				</p>
			</div>
			<div className="flex gap-2">
				<Button type="button" variant="outline" onClick={onBack}>
					Kembali
				</Button>
				<Button
					type="button"
					className="flex-1"
					disabled={!valid}
					onClick={onNext}
				>
					Lanjut
				</Button>
			</div>
		</section>
	);
}

function SummaryStep({
	village,
	term,
	hasRw,
	pending,
	error,
	onBack,
	onSubmit,
}: Readonly<{
	village: VillageCodeLookup;
	term: string;
	hasRw: boolean;
	pending: boolean;
	error: string | null;
	onBack: () => void;
	onSubmit: () => void;
}>) {
	return (
		<section aria-labelledby="langkah-selesai" className="flex flex-col gap-4">
			<h2
				id="langkah-selesai"
				tabIndex={-1}
				className="text-base font-medium outline-none"
			>
				Periksa kembali
			</h2>
			<dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 border p-4 text-sm/relaxed">
				<dt className="text-muted-foreground">Desa</dt>
				<dd>
					{village.village}, Kec. {village.district}, {village.regency},{" "}
					{village.province}
				</dd>
				<dt className="text-muted-foreground">Kode desa</dt>
				<dd>{village.code}</dd>
				<dt className="text-muted-foreground">Zona waktu</dt>
				<dd>{zoneLabel(village.time_zone)}</dd>
				<dt className="text-muted-foreground">Sebutan wilayah</dt>
				<dd>{term}</dd>
				<dt className="text-muted-foreground">Tingkat wilayah</dt>
				<dd>{hasRw ? "RW dan RT" : "RT saja"}</dd>
			</dl>
			{error ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{error}
				</p>
			) : null}
			<div className="flex gap-2">
				<Button type="button" variant="outline" onClick={onBack}>
					Kembali
				</Button>
				<Button
					type="button"
					className="flex-1"
					disabled={pending}
					onClick={onSubmit}
				>
					{pending ? "Memproses…" : "Siapkan desa"}
				</Button>
			</div>
		</section>
	);
}
