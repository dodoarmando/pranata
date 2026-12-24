import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import { toast } from "sonner";
import { useDocumentTitle } from "@/admin/document-title";
import { RequirePermission } from "@/admin/require-permission";
import { useStaleWrite } from "@/admin/stale-write";
import type {
	MediaRef,
	OfficeHours,
	SocialKind,
	SocialLink,
	TileSource,
	VillageSettings,
} from "@/api/generated/model";
import {
	getGetPublicVillageQueryKey,
	getPublicVillage,
} from "@/api/generated/public/public";
import {
	getGetVillageSettingsQueryKey,
	getVillageSettings,
	useGetVillageSettings,
	usePutVillageSettings,
} from "@/api/generated/village/village";
import { ImageUpload } from "@/components/image-upload";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { contrastWithWhite, isHexColour, MIN_CONTRAST } from "@/lib/colour";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";
import { DAY_LABELS, groupOfficeHours } from "@/lib/office-hours";

export const Route = createFileRoute("/admin/desa/pengaturan")({
	component: () => {
		useDocumentTitle("Pengaturan desa");
		return (
			<RequirePermission permission="village.manage">
				<SettingsPage />
			</RequirePermission>
		);
	},
});

const PRODUCT_COLOUR = "#006d4b";
const TERM_SUGGESTIONS = ["Dusun", "Banjar", "Jorong", "Lingkungan", "Kampung"];
const TERM_MAX = 20;
const DAYS = [1, 2, 3, 4, 5, 6, 7];
const DEFAULT_OPENS = "08:00";
const DEFAULT_CLOSES = "15:00";
const ZONES: Record<string, string> = {
	"Asia/Jakarta": "WIB",
	"Asia/Makassar": "WITA",
	"Asia/Jayapura": "WIT",
};

const SOCIAL: { kind: SocialKind; label: string }[] = [
	{ kind: "facebook", label: "Facebook" },
	{ kind: "instagram", label: "Instagram" },
	{ kind: "youtube", label: "YouTube" },
	{ kind: "tiktok", label: "TikTok" },
	{ kind: "x", label: "X" },
];

const TILE_ITEMS: { value: TileSource; label: string }[] = [
	{ value: "openstreetmap", label: "OpenStreetMap" },
	{ value: "esri_world_imagery", label: "Citra satelit (Esri)" },
];

interface DayState {
	open: boolean;
	opens: string;
	closes: string;
}

function SettingsPage() {
	const settings = useGetVillageSettings();
	const village = useQuery({
		queryKey: getGetPublicVillageQueryKey(),
		queryFn: ({ signal }) => getPublicVillage({ signal }),
	});

	if (settings.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(settings.error.messageCode)}
			</p>
		);
	}
	if (!settings.data) {
		return (
			<div className="mx-auto flex max-w-3xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
		);
	}
	const zone = village.data
		? (ZONES[village.data.time_zone] ?? village.data.time_zone)
		: "";
	return <SettingsForm settings={settings.data} zone={zone} />;
}

function daysFrom(hours: OfficeHours[]): Record<number, DayState> {
	const days: Record<number, DayState> = {};
	for (const day of DAYS) {
		const entry = hours.find((h) => h.day === day);
		days[day] = {
			open: entry !== undefined,
			opens: entry?.opens ?? DEFAULT_OPENS,
			closes: entry?.closes ?? DEFAULT_CLOSES,
		};
	}
	return days;
}

function socialFrom(links: SocialLink[]): Record<SocialKind, string> {
	const urls: Record<SocialKind, string> = {
		facebook: "",
		instagram: "",
		youtube: "",
		tiktok: "",
		x: "",
	};
	for (const link of links) urls[link.kind] = link.url;
	return urls;
}

const orNull = (value: string) => (value.trim() === "" ? null : value.trim());

function SettingsForm({
	settings,
	zone,
}: Readonly<{ settings: VillageSettings; zone: string }>) {
	const queryClient = useQueryClient();
	const [logo, setLogo] = useState<MediaRef | null>(settings.logo ?? null);
	const [colour, setColour] = useState(settings.primary_colour ?? "");
	const [term, setTerm] = useState(settings.hamlet_term);
	const [hasRw, setHasRw] = useState(settings.region_has_rw);
	const [address, setAddress] = useState(settings.office.address ?? "");
	const [postalCode, setPostalCode] = useState(
		settings.office.postal_code ?? "",
	);
	const [phone, setPhone] = useState(settings.office.phone ?? "");
	const [whatsapp, setWhatsapp] = useState(settings.office.whatsapp ?? "");
	const [email, setEmail] = useState(settings.office.email ?? "");
	const [days, setDays] = useState(() => daysFrom(settings.office_hours));
	const [social, setSocial] = useState(() => socialFrom(settings.social_links));
	const [tiles, setTiles] = useState<TileSource>(settings.tile_source);
	const [serviceUrl, setServiceUrl] = useState(settings.service_url ?? "");
	// Opaque concurrency token: sent back exactly as received, never parsed.
	const [updatedAt, setUpdatedAt] = useState(settings.updated_at);
	const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});

	const save = usePutVillageSettings({
		mutation: {
			onSuccess: (saved) => {
				setUpdatedAt(saved.updated_at);
				setFieldErrors({});
				queryClient.setQueryData(getGetVillageSettingsQueryKey(), saved);
				toast.success("Pengaturan desa disimpan.");
			},
			onError: (error) => {
				// The stale-write dialog asks what to do; no toast on top of it.
				if (error.code === "stale_write") return;
				const next: Record<string, string> = {};
				for (const item of error.problem?.errors ?? []) {
					next[item.field] ??= messageFor(item.code);
				}
				setFieldErrors(next);
				toast.error(messageFor(error.messageCode));
			},
		},
	});

	const colourValue = colour.trim();
	const colourOk = colourValue === "" || isHexColour(colourValue);
	const tooLight =
		colourValue !== "" &&
		isHexColour(colourValue) &&
		contrastWithWhite(colourValue) < MIN_CONTRAST;
	const shown = colourValue !== "" && colourOk ? colourValue : PRODUCT_COLOUR;
	const colourError = !colourOk
		? messageFor("colour_invalid")
		: tooLight
			? messageFor("colour_contrast")
			: (fieldErrors.primary_colour ?? null);

	const openHours: OfficeHours[] = DAYS.flatMap((day) => {
		const state = days[day] as DayState;
		return state.open
			? [{ day, opens: state.opens, closes: state.closes }]
			: [];
	});
	const socialLinks: SocialLink[] = SOCIAL.flatMap(({ kind }) => {
		const url = social[kind].trim();
		return url === "" ? [] : [{ kind, url }];
	});

	function setDay(day: number, patch: Partial<DayState>) {
		setDays((current) => ({
			...current,
			[day]: { ...(current[day] as DayState), ...patch },
		}));
	}

	function send(token: string) {
		return save.mutateAsync({
			data: {
				hamlet_term: term.trim(),
				region_has_rw: hasRw,
				logo_asset_id: logo?.id ?? null,
				primary_colour: colourValue === "" ? null : colourValue.toLowerCase(),
				office: {
					address: orNull(address),
					postal_code: orNull(postalCode),
					phone: orNull(phone),
					email: orNull(email),
					whatsapp: orNull(whatsapp),
				},
				office_hours: openHours,
				social_links: socialLinks,
				tile_source: tiles,
				service_url: orNull(serviceUrl),
				updated_at: token,
			},
		});
	}

	// Replaces the local edits with what is live now.
	function adopt(latest: VillageSettings) {
		queryClient.setQueryData(getGetVillageSettingsQueryKey(), latest);
		setUpdatedAt(latest.updated_at);
		setLogo(latest.logo ?? null);
		setColour(latest.primary_colour ?? "");
		setTerm(latest.hamlet_term);
		setHasRw(latest.region_has_rw);
		setAddress(latest.office.address ?? "");
		setPostalCode(latest.office.postal_code ?? "");
		setPhone(latest.office.phone ?? "");
		setWhatsapp(latest.office.whatsapp ?? "");
		setEmail(latest.office.email ?? "");
		setDays(daysFrom(latest.office_hours));
		setSocial(socialFrom(latest.social_links));
		setTiles(latest.tile_source);
		setServiceUrl(latest.service_url ?? "");
		setFieldErrors({});
		toast.success("Data terbaru dimuat.");
	}

	const stale = useStaleWrite({
		refetch: () => getVillageSettings(),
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

	const logoVariant = logo ? pickVariant(logo.variants) : undefined;

	return (
		<div className="mx-auto flex max-w-3xl flex-col gap-4">
			<div>
				<h2 className="text-xl font-semibold">Pengaturan desa</h2>
				<p className="text-xs/relaxed text-muted-foreground">
					Pilihan desa yang tidak ditentukan oleh kode desa.
				</p>
			</div>

			<Card>
				<CardHeader>
					<CardTitle>Identitas visual</CardTitle>
					<CardDescription>
						Logo dan warna utama yang tampil di situs desa.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					<div className="flex flex-col gap-2">
						<Label>Logo desa</Label>
						{logoVariant ? (
							<img
								src={logoVariant.url}
								alt="Logo desa saat ini"
								className="max-h-24 w-fit rounded-lg border object-contain p-2"
							/>
						) : (
							<p className="text-xs/relaxed text-muted-foreground">
								Belum ada logo.
							</p>
						)}
						<ImageUpload
							multiple={false}
							label={logo ? "Ganti logo" : "Unggah logo"}
							onUploaded={(asset) =>
								setLogo({ id: asset.id, variants: asset.variants })
							}
						/>
						<p className="text-xs/relaxed text-muted-foreground">
							PNG atau WebP, sebaiknya berlatar transparan.
						</p>
						{logo ? (
							<div>
								<Button
									type="button"
									variant="ghost"
									size="sm"
									onClick={() => setLogo(null)}
								>
									Hapus logo
								</Button>
							</div>
						) : null}
					</div>
					<Row
						id="warna"
						label="Warna utama"
						hint={`Kode heksadesimal, mis. ${PRODUCT_COLOUR.toUpperCase()}. Kosongkan untuk warna bawaan.`}
						error={colourError}
					>
						<div className="flex flex-wrap items-center gap-3">
							<Input
								id="warna"
								name="primary_colour"
								autoComplete="off"
								placeholder={PRODUCT_COLOUR.toUpperCase()}
								className="w-40"
								value={colour}
								aria-invalid={colourError ? true : undefined}
								aria-describedby="warna-hint warna-error"
								onChange={(event) => setColour(event.target.value)}
							/>
							<span
								aria-hidden="true"
								data-testid="colour-swatch"
								className="size-8 rounded-md border"
								style={{ backgroundColor: shown }}
							/>
							<span
								aria-hidden="true"
								className="rounded-lg px-3 py-1.5 text-xs/relaxed font-medium text-white"
								style={{ backgroundColor: shown }}
							>
								Layanan Desa
							</span>
						</div>
					</Row>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Wilayah</CardTitle>
					<CardDescription>
						Sebutan wilayah di bawah desa dan tingkat RW.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					<Row
						id="sebutan"
						label="Sebutan wilayah di bawah desa"
						error={fieldErrors.hamlet_term ?? null}
					>
						<Input
							id="sebutan"
							name="hamlet_term"
							maxLength={TERM_MAX}
							autoComplete="off"
							aria-describedby="sebutan-error"
							value={term}
							onChange={(event) => setTerm(event.target.value)}
						/>
						<div className="flex flex-wrap gap-2">
							{TERM_SUGGESTIONS.map((suggestion) => (
								<Button
									key={suggestion}
									type="button"
									variant="outline"
									size="sm"
									onClick={() => setTerm(suggestion)}
								>
									{suggestion}
								</Button>
							))}
						</div>
					</Row>
					<div className="flex flex-col gap-1">
						<Label className="gap-2 font-normal">
							<Checkbox
								checked={hasRw}
								aria-describedby="rw-hint"
								onCheckedChange={(checked) => setHasRw(checked === true)}
							/>
							Desa memakai RW
						</Label>
						<p id="rw-hint" className="text-xs/relaxed text-muted-foreground">
							Bila tidak, RT langsung berada di bawah {term.trim() || "wilayah"}
							.
						</p>
					</div>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Kantor desa</CardTitle>
					<CardDescription>
						Kontak yang tampil di bagian bawah situs. Semua boleh kosong.
					</CardDescription>
				</CardHeader>
				<CardContent className="grid gap-4 sm:grid-cols-2">
					<div className="sm:col-span-2">
						<Row
							id="alamat"
							label="Alamat"
							error={fieldErrors["office.address"] ?? null}
						>
							<Input
								id="alamat"
								name="address"
								autoComplete="off"
								aria-describedby="alamat-error"
								value={address}
								onChange={(event) => setAddress(event.target.value)}
							/>
						</Row>
					</div>
					<Row
						id="kode-pos"
						label="Kode pos"
						error={fieldErrors["office.postal_code"] ?? null}
					>
						<Input
							id="kode-pos"
							name="postal_code"
							inputMode="numeric"
							autoComplete="off"
							aria-describedby="kode-pos-error"
							value={postalCode}
							onChange={(event) => setPostalCode(event.target.value)}
						/>
					</Row>
					<Row
						id="telepon"
						label="Telepon"
						error={fieldErrors["office.phone"] ?? null}
					>
						<Input
							id="telepon"
							name="phone"
							type="tel"
							autoComplete="off"
							aria-describedby="telepon-error"
							value={phone}
							onChange={(event) => setPhone(event.target.value)}
						/>
					</Row>
					<Row
						id="whatsapp"
						label="WhatsApp"
						error={fieldErrors["office.whatsapp"] ?? null}
					>
						<Input
							id="whatsapp"
							name="whatsapp"
							type="tel"
							autoComplete="off"
							aria-describedby="whatsapp-error"
							value={whatsapp}
							onChange={(event) => setWhatsapp(event.target.value)}
						/>
					</Row>
					<Row
						id="email"
						label="Email"
						error={fieldErrors["office.email"] ?? null}
					>
						<Input
							id="email"
							name="email"
							type="email"
							autoComplete="off"
							aria-describedby="email-error"
							value={email}
							onChange={(event) => setEmail(event.target.value)}
						/>
					</Row>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Jam pelayanan</CardTitle>
					<CardDescription>
						Centang "Buka" pada hari kantor melayani.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-3">
					{DAYS.map((day) => {
						const state = days[day] as DayState;
						const name = DAY_LABELS[day];
						return (
							<div key={day} className="flex flex-wrap items-center gap-3">
								<span className="w-20 text-xs/relaxed font-medium">{name}</span>
								<Label className="gap-2 font-normal">
									<Checkbox
										checked={state.open}
										aria-label={`Buka ${name}`}
										onCheckedChange={(checked) =>
											setDay(day, { open: checked === true })
										}
									/>
									Buka
								</Label>
								<Input
									type="time"
									aria-label={`Jam buka ${name}`}
									className="w-32"
									disabled={!state.open}
									value={state.opens}
									onChange={(event) =>
										setDay(day, { opens: event.target.value })
									}
								/>
								<span aria-hidden="true">–</span>
								<Input
									type="time"
									aria-label={`Jam tutup ${name}`}
									className="w-32"
									disabled={!state.open}
									value={state.closes}
									onChange={(event) =>
										setDay(day, { closes: event.target.value })
									}
								/>
							</div>
						);
					})}
					{fieldErrors.office_hours ? (
						<p role="alert" className="text-xs/relaxed text-destructive">
							{fieldErrors.office_hours}
						</p>
					) : null}
					<div className="rounded-lg border p-3">
						<p className="mb-1 text-xs/relaxed font-medium">Tampil di situs</p>
						<ul data-testid="hours-preview" className="text-xs/relaxed">
							{groupOfficeHours(openHours).map((line) => (
								<li key={line.days}>
									{line.days}: {line.hours}
									{line.hours === "Tutup" || zone === "" ? "" : ` ${zone}`}
								</li>
							))}
						</ul>
					</div>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Media sosial</CardTitle>
					<CardDescription>
						Tautan https di situs milik jaringannya sendiri. Kosongkan bila
						tidak ada.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					{SOCIAL.map(({ kind, label }) => (
						<Row key={kind} id={`sosial-${kind}`} label={label}>
							<Input
								id={`sosial-${kind}`}
								name={kind}
								type="url"
								autoComplete="off"
								value={social[kind]}
								onChange={(event) =>
									setSocial((current) => ({
										...current,
										[kind]: event.target.value,
									}))
								}
							/>
						</Row>
					))}
					{fieldErrors.social_links ? (
						<p role="alert" className="text-xs/relaxed text-destructive">
							{fieldErrors.social_links}
						</p>
					) : null}
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Peta</CardTitle>
					<CardDescription>Gambar dasar peta di situs.</CardDescription>
				</CardHeader>
				<CardContent>
					<Select
						items={TILE_ITEMS}
						value={tiles}
						onValueChange={(value) => {
							if (value) setTiles(value as TileSource);
						}}
					>
						<SelectTrigger aria-label="Sumber peta" className="w-60">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{TILE_ITEMS.map((item) => (
								<SelectItem key={item.value} value={item.value}>
									{item.label}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Layanan desa</CardTitle>
					<CardDescription>Alamat layanan di luar situs ini.</CardDescription>
				</CardHeader>
				<CardContent>
					<Row
						id="layanan"
						label="Alamat layanan"
						hint={'Tombol "Layanan Desa" di situs hanya tampil bila diisi.'}
						error={fieldErrors.service_url ?? null}
					>
						<Input
							id="layanan"
							name="service_url"
							type="url"
							autoComplete="off"
							aria-describedby="layanan-hint layanan-error"
							value={serviceUrl}
							onChange={(event) => setServiceUrl(event.target.value)}
						/>
					</Row>
				</CardContent>
			</Card>

			{stale.dialog}

			<div className="sticky bottom-0 -mx-4 border-t bg-background/95 p-3 backdrop-blur md:static md:mx-0 md:border-0 md:bg-transparent md:p-0">
				<Button
					type="button"
					size="lg"
					disabled={save.isPending || !colourOk || tooLight}
					onClick={() => void submit()}
				>
					{save.isPending ? "Menyimpan…" : "Simpan"}
				</Button>
			</div>
		</div>
	);
}

// A labelled field with an optional hint and error line.
function Row({
	id,
	label,
	hint,
	error,
	children,
}: Readonly<{
	id: string;
	label: string;
	hint?: string;
	error?: string | null;
	children: ReactNode;
}>) {
	return (
		<div className="flex flex-col gap-2">
			<Label htmlFor={id}>{label}</Label>
			{children}
			{hint ? (
				<p id={`${id}-hint`} className="text-xs/relaxed text-muted-foreground">
					{hint}
				</p>
			) : null}
			<p
				id={`${id}-error`}
				role={error ? "alert" : undefined}
				className="text-xs/relaxed text-destructive empty:hidden"
			>
				{error}
			</p>
		</div>
	);
}
