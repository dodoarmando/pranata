import { useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { TriangleAlertIcon } from "lucide-react";
import { useCallback, useState } from "react";
import { toast } from "sonner";
import { fieldMessages } from "@/admin/home-lists/shared";
import { useStaleWrite } from "@/admin/stale-write";
import type { HeadsWelcome } from "@/api/generated/model";
import {
	getGetHeadsWelcomeQueryKey,
	getHeadsWelcome,
	useGetHeadsWelcome,
	usePutHeadsWelcome,
} from "@/api/generated/website/website";
import { ImageUpload } from "@/components/image-upload";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import {
	Field,
	FieldDescription,
	FieldError,
	FieldLabel,
} from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";
import { formatDate } from "@/lib/tenure-labels";

const TEXT_MAX = 3000;

/** "Sambutan Kepala Desa": the short welcome and portrait on the home page. */
export function WelcomeScreen() {
	const welcome = useGetHeadsWelcome();
	if (welcome.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(welcome.error.messageCode)}
			</p>
		);
	}
	if (!welcome.data) {
		return (
			<div className="mx-auto flex max-w-3xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
		);
	}
	return <WelcomeForm welcome={welcome.data} />;
}

/** Why the welcome needs attention, from the head's Tenure. */
function SignerWarning({ welcome }: Readonly<{ welcome: HeadsWelcome }>) {
	if (welcome.warning === "head_tenure_ended" && welcome.signer) {
		const ended = welcome.signer.ends_on;
		return (
			<Alert>
				<TriangleAlertIcon aria-hidden="true" />
				<AlertTitle>Sambutan Kepala Desa perlu diperbarui</AlertTitle>
				<AlertDescription>
					Teks masih ditandatangani {welcome.signer.name}, yang masa jabatannya
					berakhir {ended ? formatDate(ended) : "baru-baru ini"}.
				</AlertDescription>
			</Alert>
		);
	}
	if (welcome.warning === "no_village_head") {
		return (
			<Alert>
				<TriangleAlertIcon aria-hidden="true" />
				<AlertTitle>Belum ada Kepala Desa yang tercatat.</AlertTitle>
				<AlertDescription>
					<Link to="/admin/desa/perangkat">Catat di Perangkat desa</Link>
				</AlertDescription>
			</Alert>
		);
	}
	return null;
}

function WelcomeForm({ welcome }: Readonly<{ welcome: HeadsWelcome }>) {
	const queryClient = useQueryClient();
	const [portrait, setPortrait] = useState(welcome.portrait ?? null);
	const [text, setText] = useState(welcome.text ?? "");
	const [errors, setErrors] = useState<Record<string, string>>({});
	// Opaque concurrency token: sent back exactly as received, never parsed.
	const [updatedAt, setUpdatedAt] = useState(welcome.updated_at);
	const save = usePutHeadsWelcome({
		mutation: {
			onSuccess: (saved) => {
				setUpdatedAt(saved.updated_at);
				setErrors({});
				queryClient.setQueryData(getGetHeadsWelcomeQueryKey(), saved);
				toast.success("Sambutan disimpan.");
			},
			onError: (error) => {
				// The stale-write dialog asks what to do; no toast on top of it.
				if (error.code === "stale_write") return;
				setErrors(fieldMessages(error));
				toast.error(messageFor(error.messageCode));
			},
		},
	});

	const send = useCallback(
		(token: string) =>
			save.mutateAsync({
				data: {
					text: text.trim() === "" ? null : text,
					portrait_asset_id: portrait?.id ?? null,
					updated_at: token,
				},
			}),
		[save.mutateAsync, text, portrait],
	);

	// Replaces the local edits with what is live now.
	function adopt(latest: HeadsWelcome) {
		queryClient.setQueryData(getGetHeadsWelcomeQueryKey(), latest);
		setUpdatedAt(latest.updated_at);
		setPortrait(latest.portrait ?? null);
		setText(latest.text ?? "");
		setErrors({});
		toast.success("Data terbaru dimuat.");
	}

	const stale = useStaleWrite({
		refetch: () => getHeadsWelcome(),
		resend: send,
		discard: adopt,
	});

	async function submit() {
		try {
			await send(updatedAt);
		} catch (error) {
			stale.onError(error);
		}
	}

	const preview = portrait ? pickVariant(portrait.variants, 480) : undefined;
	const signer = welcome.signer;

	return (
		<form
			className="mx-auto flex max-w-3xl flex-col gap-4"
			onSubmit={(event) => {
				event.preventDefault();
				void submit();
			}}
		>
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div>
					<h2 className="text-xl font-semibold">Sambutan Kepala Desa</h2>
					<p className="text-xs/relaxed text-muted-foreground">
						Sambutan singkat dengan foto potret Kepala Desa di beranda.
					</p>
				</div>
				<div className="flex items-center gap-2">
					<Button
						variant="outline"
						nativeButton={false}
						render={<a href="/" target="_blank" rel="noreferrer" />}
					>
						Lihat situs
					</Button>
					<Button type="submit" disabled={save.isPending}>
						{save.isPending ? "Menyimpan…" : "Simpan"}
					</Button>
				</div>
			</div>

			<SignerWarning welcome={welcome} />

			<Card>
				<CardHeader>
					<CardTitle>Foto Kepala Desa</CardTitle>
					<CardDescription>
						PNG latar transparan, potret setengah badan.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					{preview ? (
						<img
							src={preview.url}
							alt="Foto Kepala Desa saat ini"
							className="max-h-64 w-auto max-w-full self-start rounded-lg border bg-muted/40 object-contain"
						/>
					) : (
						<p className="text-xs/relaxed text-muted-foreground">
							Belum ada foto.
						</p>
					)}
					<ImageUpload
						multiple={false}
						label={portrait ? "Ganti foto" : "Unggah foto"}
						onUploaded={(asset) =>
							setPortrait({ id: asset.id, variants: asset.variants })
						}
					/>
					{portrait ? (
						<div>
							<Button
								type="button"
								variant="ghost"
								size="sm"
								onClick={() => setPortrait(null)}
							>
								Hapus foto
							</Button>
						</div>
					) : null}
					{errors.portrait_asset_id ? (
						<p role="alert" className="text-xs/relaxed text-destructive">
							{errors.portrait_asset_id}
						</p>
					) : null}
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Teks sambutan</CardTitle>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					<div className="flex flex-col gap-1">
						<p className="text-xs/relaxed font-medium">
							Penanda tangan:{" "}
							{signer ? `${signer.name} · ${signer.title}` : "—"}
						</p>
						<p className="text-xs/relaxed text-muted-foreground">
							Diambil dari perangkat desa yang sedang menjabat.
						</p>
					</div>
					<Field data-invalid={errors.text ? true : undefined}>
						<FieldLabel htmlFor="sambutan-teks">Sambutan</FieldLabel>
						<Textarea
							id="sambutan-teks"
							rows={7}
							maxLength={TEXT_MAX}
							value={text}
							aria-invalid={errors.text ? true : undefined}
							onChange={(event) => setText(event.target.value)}
						/>
						<FieldDescription>
							Pisahkan paragraf dengan satu baris kosong.
						</FieldDescription>
						{errors.text ? (
							<FieldError role="alert">{errors.text}</FieldError>
						) : null}
					</Field>
				</CardContent>
			</Card>

			{stale.dialog}
		</form>
	);
}
