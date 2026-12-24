import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { type ReactNode, useEffect, useState } from "react";
import { toast } from "sonner";
import { useDocumentTitle } from "@/admin/document-title";
import {
	AdminPage,
	FormBar,
	FormSection,
	PageError,
	PageLoading,
	SaveButton,
} from "@/admin/page";
import { RequirePermission } from "@/admin/require-permission";
import { useStaleWrite } from "@/admin/stale-write";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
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
import {
	contrastWithWhite,
	isHexColour,
	MIN_CONTRAST,
	VILLAGE_COLOURS,
} from "@/lib/colour";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";
import { DAY_LABELS, groupOfficeHours } from "@/lib/office-hours";
import { isSocialLink, SOCIAL_EXAMPLES, withHttps } from "@/lib/social-links";

const HEAD = {
	title: "Pengaturan desa",
	description: "Pilihan desa yang tidak ditentukan oleh kode desa.",
};

// The Village's colour: ready ones to tap, the browser's own picker for any
// other, and its code for whoever has one from the logo's designer.
function ColourField({
	value,
	shown,
	invalid,
	onChange,
}: Readonly<{
	value: string;
	// The colour in effect: the typed one, or the product's while none is valid.
	shown: string;
	invalid: boolean;
	onChange: (colour: string) => void;
}>) {
	return (
		<div className="grid gap-3">
			<fieldset className="flex flex-wrap gap-2">
				<legend className="sr-only">Warna siap pakai</legend>
				{VILLAGE_COLOURS.map(({ name, hex }) => {
					const chosen = shown.toLowerCase() === hex;
					return (
						<Button
							key={hex}
							type="button"
							variant="outline"
							size="sm"
							aria-pressed={chosen}
							className="aria-pressed:border-foreground aria-pressed:ring-1 aria-pressed:ring-foreground"
							onClick={() => onChange(hex)}
						>
							<span
								aria-hidden="true"
								className="size-4 rounded-full"
								style={{ backgroundColor: hex }}
							/>
							{name}
						</Button>
					);
				})}
			</fieldset>
			<div className="flex flex-wrap items-center gap-3">
				<Input
					type="color"
					aria-label="Ambil warna lain"
					className="w-12 cursor-pointer p-1"
					value={shown.toLowerCase()}
					onChange={(event) => onChange(event.target.value)}
				/>
				<Input
					id="warna"
					name="primary_colour"
					autoComplete="off"
					placeholder={PRODUCT_COLOUR.toUpperCase()}
					className="w-32"
					value={value}
					aria-invalid={invalid ? true : undefined}
					aria-describedby="warna-hint warna-error"
					onChange={(event) => onChange(event.target.value)}
				/>
				<span
					aria-hidden="true"
					className="rounded-lg px-3 py-1.5 text-sm/relaxed font-medium text-white"
					style={{ backgroundColor: shown }}
				>
					Contoh tombol
				</span>
			</div>
		</div>
	);
}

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

// The API's field names and the inputs they stand for, from top to bottom.
const FIELD_ORDER = [
	["primary_colour", "warna"],
	["hamlet_term", "sebutan"],
	["office.address", "alamat"],
	["office.postal_code", "kode-pos"],
	["office.phone", "telepon"],
	["office.whatsapp", "whatsapp"],
	["office.email", "email"],
	["service_url", "layanan"],
] as const;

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
			<AdminPage {...HEAD}>
				<PageError>{messageFor(settings.error.messageCode)}</PageError>
			</AdminPage>
		);
	}
	if (!settings.data) {
		return (
			<AdminPage {...HEAD}>
				<PageLoading />
			</AdminPage>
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
	const [badSocial, setBadSocial] = useState<SocialKind[]>([]);
	const [tiles, setTiles] = useState<TileSource>(settings.tile_source);
	const [serviceUrl, setServiceUrl] = useState(settings.service_url ?? "");
	// Opaque concurrency token: sent back exactly as received, never parsed.
	const [updatedAt, setUpdatedAt] = useState(settings.updated_at);
	const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});

	// A refused field may be far above the button: go to the first one.
	useEffect(() => {
		const field = FIELD_ORDER.find(([name]) => fieldErrors[name]);
		if (field) document.getElementById(field[1])?.focus();
	}, [fieldErrors]);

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
		const url = withHttps(social[kind]);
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

	const guard = useUnsavedGuard(
		{
			logo,
			colour,
			term,
			hasRw,
			address,
			postalCode,
			phone,
			whatsapp,
			email,
			days,
			social,
			tiles,
			serviceUrl,
		},
		updatedAt,
	);

	async function submit() {
		// What is wrong may be far above the button: go there.
		const bad = socialLinks
			.filter(({ kind, url }) => !isSocialLink(kind, url))
			.map(({ kind }) => kind);
		setBadSocial(bad);
		const wrong =
			!colourOk || tooLight ? "warna" : bad[0] ? `sosial-${bad[0]}` : null;
		if (wrong) {
			document.getElementById(wrong)?.focus();
			toast.error(messageFor("validation_failed"));
			return;
		}
		try {
			await send(updatedAt);
		} catch (error) {
			stale.onError(error);
		}
	}

	const logoVariant = logo ? pickVariant(logo.variants) : undefined;

	return (
		<AdminPage {...HEAD}>
			<FormSection
				title="Identitas visual"
				description="Logo dan warna utama yang tampil di situs desa."
			>
				<div className="flex flex-col gap-2">
					<Label>Logo desa</Label>
					{logoVariant ? (
						<img
							src={logoVariant.url}
							alt="Logo desa saat ini"
							className="max-h-24 w-fit rounded-lg border object-contain p-2"
						/>
					) : (
						<p className="text-sm/relaxed text-muted-foreground">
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
					<p className="text-sm/relaxed text-muted-foreground">
						PNG, JPG atau WebP. Paling baik PNG berlatar transparan.
					</p>
					{logo ? (
						<div>
							<Button
								type="button"
								variant="ghost"
								size="sm"
								className="-ml-2.5"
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
					hint="Pilih salah satu warna, atau ambil warna lain dengan kotak warna. Kosongkan kodenya untuk warna bawaan."
					error={colourError}
				>
					<ColourField
						value={colour}
						shown={shown}
						invalid={colourError !== null}
						onChange={setColour}
					/>
				</Row>
			</FormSection>

			<FormSection
				title="Wilayah"
				description="Sebutan wilayah di bawah desa dan tingkat RW."
			>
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
					<p id="rw-hint" className="text-sm/relaxed text-muted-foreground">
						Bila tidak, RT langsung berada di bawah {term.trim() || "wilayah"}.
					</p>
				</div>
			</FormSection>

			<FormSection
				title="Kantor desa"
				description="Kontak yang tampil di bagian bawah situs. Semua boleh kosong."
			>
				<div className="grid gap-4 sm:grid-cols-2">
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
				</div>
			</FormSection>

			<FormSection
				title="Jam pelayanan"
				description={<>Centang "Buka" pada hari kantor melayani.</>}
			>
				<div className="flex flex-col gap-3">
					{DAYS.map((day) => {
						const state = days[day] as DayState;
						const name = DAY_LABELS[day];
						return (
							<div key={day} className="flex flex-wrap items-center gap-3">
								<span className="w-20 text-sm/relaxed font-medium">{name}</span>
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
						<p role="alert" className="text-sm/relaxed text-destructive">
							{fieldErrors.office_hours}
						</p>
					) : null}
					<div className="rounded-lg border p-3">
						<p className="mb-1 text-sm/relaxed font-medium">Tampil di situs</p>
						<ul data-testid="hours-preview" className="text-sm/relaxed">
							{groupOfficeHours(openHours).map((line) => (
								<li key={line.days}>
									{line.days}: {line.hours}
									{line.hours === "Tutup" || zone === "" ? "" : ` ${zone}`}
								</li>
							))}
						</ul>
					</div>
				</div>
			</FormSection>

			<FormSection
				title="Media sosial"
				description="Tempel alamat halaman resmi desa. Kosongkan bila tidak ada."
			>
				{SOCIAL.map(({ kind, label }) => (
					<Row
						key={kind}
						id={`sosial-${kind}`}
						label={label}
						error={
							badSocial.includes(kind)
								? `Tempel alamat lengkapnya, mis. https://${SOCIAL_EXAMPLES[kind]}.`
								: null
						}
					>
						<Input
							id={`sosial-${kind}`}
							name={kind}
							type="text"
							inputMode="url"
							autoComplete="off"
							placeholder={SOCIAL_EXAMPLES[kind]}
							value={social[kind]}
							aria-invalid={badSocial.includes(kind) ? true : undefined}
							aria-describedby={`sosial-${kind}-error`}
							onBlur={() =>
								setSocial((current) => ({
									...current,
									[kind]: withHttps(current[kind]),
								}))
							}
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
					<p role="alert" className="text-sm/relaxed text-destructive">
						{fieldErrors.social_links}
					</p>
				) : null}
			</FormSection>

			<FormSection title="Peta" description="Gambar dasar peta di situs.">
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
			</FormSection>

			<FormSection
				title="Layanan desa"
				description="Alamat layanan di luar situs ini."
			>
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
			</FormSection>

			{stale.dialog}
			{guard}

			<FormBar>
				<SaveButton
					type="button"
					pending={save.isPending}
					onClick={() => void submit()}
				/>
			</FormBar>
		</AdminPage>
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
				<p id={`${id}-hint`} className="text-sm/relaxed text-muted-foreground">
					{hint}
				</p>
			) : null}
			<p
				id={`${id}-error`}
				role={error ? "alert" : undefined}
				className="text-sm/relaxed text-destructive empty:hidden"
			>
				{error}
			</p>
		</div>
	);
}
