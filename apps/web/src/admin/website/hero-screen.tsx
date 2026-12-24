import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { toast } from "sonner";
import { fieldMessages } from "@/admin/home-lists/shared";
import {
	AdminPage,
	FormBar,
	FormSection,
	PageError,
	PageLoading,
	SaveButton,
} from "@/admin/page";
import { SiteAddressInput } from "@/admin/site-address-input";
import { useStaleWrite } from "@/admin/stale-write";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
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
	Field,
	FieldDescription,
	FieldError,
	FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";

const HEADING_MAX = 120;
const LEAD_MAX = 300;
const LABEL_MAX = 30;
const TARGET_MAX = 500;

const HEAD = {
	title: "Foto pembuka",
	description: "Foto dan teks pembuka di bagian atas beranda situs.",
};

/** "Foto pembuka": the photo and the opening text at the top of the home page. */
export function HeroScreen() {
	const hero = useGetHomeHero();
	if (hero.isError) {
		return (
			<AdminPage {...HEAD}>
				<PageError>{messageFor(hero.error.messageCode)}</PageError>
			</AdminPage>
		);
	}
	if (!hero.data) {
		return (
			<AdminPage {...HEAD}>
				<PageLoading />
			</AdminPage>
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
				toast.success("Foto pembuka disimpan.");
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

	const guard = useUnsavedGuard(
		{ photo, heading, lead, label, target },
		updatedAt,
	);

	async function submit() {
		try {
			await send(updatedAt);
		} catch (error) {
			stale.onError(error);
		}
	}

	const preview = photo ? pickVariant(photo.variants) : undefined;
	const small =
		photo !== null && Math.max(...photo.variants.map((v) => v.width)) < 1600;

	return (
		<AdminPage {...HEAD}>
			<form
				className="flex flex-1 flex-col gap-5"
				onSubmit={(event) => {
					event.preventDefault();
					void submit();
				}}
			>
				<FormSection
					title="Foto"
					description="Foto mendatar, paling baik 1920 × 1080 piksel atau lebih. Bagian kirinya tertutup warna desa untuk teks."
				>
					{preview ? (
						<img
							src={preview.url}
							alt="Foto pembuka saat ini"
							className="max-h-64 w-full rounded-lg object-cover"
						/>
					) : (
						<p className="text-sm/relaxed text-muted-foreground">
							Belum ada foto.
						</p>
					)}
					<ImageUpload
						multiple={false}
						label={photo ? "Ganti foto" : "Unggah foto"}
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
								className="-ml-2.5"
								onClick={() => setPhoto(null)}
							>
								Hapus foto
							</Button>
						</div>
					) : null}
					{small ? (
						<p className="text-sm/relaxed font-medium text-warning">
							Foto ini kecil dan bisa tampak buram di layar lebar. Pakai foto
							yang lebih besar bila ada.
						</p>
					) : null}
					{photoError ? (
						<p role="alert" className="text-sm/relaxed text-destructive">
							{photoError}
						</p>
					) : null}
				</FormSection>

				<FormSection
					title="Teks"
					description="Tombol tampil bila teks dan tujuannya sama-sama diisi."
				>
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
							<SiteAddressInput
								id="hero-tujuan-tombol"
								maxLength={TARGET_MAX}
								placeholder="Pilih halaman atau https://"
								value={target}
								aria-invalid={errors.button_target ? true : undefined}
								onValue={setTarget}
							/>
							{errors.button_target ? (
								<FieldError role="alert">{errors.button_target}</FieldError>
							) : null}
						</Field>
					</div>
					<FieldDescription>
						Klik kolom tujuan untuk memilih halaman, atau tempel alamat situs
						lain yang diawali https://.
					</FieldDescription>
				</FormSection>

				{stale.dialog}
				{guard}

				<FormBar>
					<SaveButton pending={save.isPending} />
				</FormBar>
			</form>
		</AdminPage>
	);
}
