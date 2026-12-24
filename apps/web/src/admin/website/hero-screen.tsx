import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { toast } from "sonner";
import { fieldMessages } from "@/admin/home-lists/shared";
import { useStaleWrite } from "@/admin/stale-write";
import type { HomeHero } from "@/api/generated/model";
import {
	getGetHomeHeroQueryKey,
	getHomeHero,
	useGetHomeHero,
	usePutHomeHero,
} from "@/api/generated/website/website";
import { ImageUpload } from "@/components/image-upload";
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
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";

const HEADING_MAX = 120;
const LEAD_MAX = 300;
const LABEL_MAX = 30;
const TARGET_MAX = 500;

/** "Hero beranda": the photo and the opening text at the top of the home page. */
export function HeroScreen() {
	const hero = useGetHomeHero();
	if (hero.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(hero.error.messageCode)}
			</p>
		);
	}
	if (!hero.data) {
		return (
			<div className="mx-auto flex max-w-3xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
		);
	}
	return <HeroForm hero={hero.data} />;
}

function HeroForm({ hero }: Readonly<{ hero: HomeHero }>) {
	const queryClient = useQueryClient();
	const [photo, setPhoto] = useState(hero.photo ?? null);
	const [heading, setHeading] = useState(hero.heading ?? "");
	const [lead, setLead] = useState(hero.lead ?? "");
	const [label, setLabel] = useState(hero.button_label ?? "");
	const [target, setTarget] = useState(hero.button_target ?? "");
	const [errors, setErrors] = useState<Record<string, string>>({});
	// Opaque concurrency token: sent back exactly as received, never parsed.
	const [updatedAt, setUpdatedAt] = useState(hero.updated_at);
	const save = usePutHomeHero({
		mutation: {
			onSuccess: (saved) => {
				setUpdatedAt(saved.updated_at);
				setErrors({});
				queryClient.setQueryData(getGetHomeHeroQueryKey(), saved);
				toast.success("Hero beranda disimpan.");
			},
			onError: (error) => {
				// The stale-write dialog asks what to do; no toast on top of it.
				if (error.code === "stale_write") return;
				const fields = fieldMessages(error);
				setErrors(fields);
				toast.error(messageFor(error.messageCode));
			},
		},
	});
	// Field errors name the field of the API; the photo's has no input of its own.
	const photoError = errors.photo_asset_id;

	const send = useCallback(
		(token: string) =>
			save.mutateAsync({
				data: {
					photo_asset_id: photo?.id ?? null,
					heading: heading.trim() === "" ? null : heading,
					lead: lead.trim() === "" ? null : lead,
					button_label: label.trim() === "" ? null : label,
					button_target: target.trim() === "" ? null : target,
					updated_at: token,
				},
			}),
		[save.mutateAsync, photo, heading, lead, label, target],
	);

	// Replaces the local edits with what is live now.
	function adopt(latest: HomeHero) {
		queryClient.setQueryData(getGetHomeHeroQueryKey(), latest);
		setUpdatedAt(latest.updated_at);
		setPhoto(latest.photo ?? null);
		setHeading(latest.heading ?? "");
		setLead(latest.lead ?? "");
		setLabel(latest.button_label ?? "");
		setTarget(latest.button_target ?? "");
		setErrors({});
		toast.success("Data terbaru dimuat.");
	}

	const stale = useStaleWrite({
		refetch: () => getHomeHero(),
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

	const preview = photo ? pickVariant(photo.variants) : undefined;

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
					<h2 className="text-xl font-semibold">Hero beranda</h2>
					<p className="text-xs/relaxed text-muted-foreground">
						Foto dan teks pembuka di bagian atas beranda situs.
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

			<Card>
				<CardHeader>
					<CardTitle>Foto hero</CardTitle>
					<CardDescription>
						Minimal 1920 × 1080 px. Sisi gelap untuk teks.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					{preview ? (
						<img
							src={preview.url}
							alt="Foto hero saat ini"
							className="max-h-64 w-full rounded-lg object-cover"
						/>
					) : (
						<p className="text-xs/relaxed text-muted-foreground">
							Belum ada foto hero.
						</p>
					)}
					<ImageUpload
						multiple={false}
						label={photo ? "Ganti foto hero" : "Unggah foto hero"}
						onUploaded={(asset) =>
							setPhoto({ id: asset.id, variants: asset.variants })
						}
					/>
					{photo ? (
						<div>
							<Button
								type="button"
								variant="ghost"
								size="sm"
								onClick={() => setPhoto(null)}
							>
								Hapus foto hero
							</Button>
						</div>
					) : null}
					{photoError ? (
						<p role="alert" className="text-xs/relaxed text-destructive">
							{photoError}
						</p>
					) : null}
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Teks hero</CardTitle>
					<CardDescription>
						Tombol tampil bila teks dan tujuannya sama-sama diisi.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					<Field data-invalid={errors.heading ? true : undefined}>
						<FieldLabel htmlFor="hero-judul">Judul</FieldLabel>
						<Input
							id="hero-judul"
							maxLength={HEADING_MAX}
							autoComplete="off"
							value={heading}
							aria-invalid={errors.heading ? true : undefined}
							onChange={(event) => setHeading(event.target.value)}
						/>
						{errors.heading ? (
							<FieldError role="alert">{errors.heading}</FieldError>
						) : null}
					</Field>
					<Field data-invalid={errors.lead ? true : undefined}>
						<FieldLabel htmlFor="hero-subjudul">Subjudul</FieldLabel>
						<Input
							id="hero-subjudul"
							maxLength={LEAD_MAX}
							autoComplete="off"
							value={lead}
							aria-invalid={errors.lead ? true : undefined}
							onChange={(event) => setLead(event.target.value)}
						/>
						{errors.lead ? (
							<FieldError role="alert">{errors.lead}</FieldError>
						) : null}
					</Field>
					<div className="grid gap-4 sm:grid-cols-2">
						<Field data-invalid={errors.button_label ? true : undefined}>
							<FieldLabel htmlFor="hero-teks-tombol">Teks tombol</FieldLabel>
							<Input
								id="hero-teks-tombol"
								maxLength={LABEL_MAX}
								autoComplete="off"
								value={label}
								aria-invalid={errors.button_label ? true : undefined}
								onChange={(event) => setLabel(event.target.value)}
							/>
							{errors.button_label ? (
								<FieldError role="alert">{errors.button_label}</FieldError>
							) : null}
						</Field>
						<Field data-invalid={errors.button_target ? true : undefined}>
							<FieldLabel htmlFor="hero-tujuan-tombol">
								Tujuan tombol
							</FieldLabel>
							<Input
								id="hero-tujuan-tombol"
								inputMode="url"
								maxLength={TARGET_MAX}
								autoComplete="off"
								placeholder="/berita atau https://"
								value={target}
								aria-invalid={errors.button_target ? true : undefined}
								onChange={(event) => setTarget(event.target.value)}
							/>
							{errors.button_target ? (
								<FieldError role="alert">{errors.button_target}</FieldError>
							) : null}
						</Field>
					</div>
					<FieldDescription>
						Tujuan berupa alamat di situs ini (diawali /) atau alamat https://.
					</FieldDescription>
				</CardContent>
			</Card>

			{stale.dialog}
		</form>
	);
}
