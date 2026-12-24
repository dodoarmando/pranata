import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { type ReactNode, useRef, useState } from "react";
import { toast } from "sonner";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { BoundaryCard } from "@/admin/map/boundary-card";
import {
	EMPTY_DRAFT,
	LandmarkDialog,
	type LandmarkDraft,
} from "@/admin/map/landmark-dialog";
import { LandmarksCard } from "@/admin/map/landmarks-card";
import {
	AdminPage,
	FormBar,
	FormSection,
	PageError,
	PageLoading,
} from "@/admin/page";
import { RequirePermission } from "@/admin/require-permission";
import { useUnsavedGuard } from "@/admin/unsaved-guard";
import type {
	Landmark,
	LatLng,
	VillageMap as MapData,
} from "@/api/generated/model";
import {
	getGetVillageMapQueryKey,
	getVillageMap,
	useGetVillageMap,
	usePutVillageMap,
	useReorderLandmarks,
} from "@/api/generated/village-map/village-map";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { VillageMap } from "@/components/village-map";
import { messageFor } from "@/lib/errors";
import {
	formatCoordinate,
	km2ToSquareMetres,
	kmToMetres,
	metresToKm,
	parseCoordinate,
	parseDecimal,
	squareMetresToKm2,
} from "@/lib/measures";
import { move } from "@/lib/reorder";

export const Route = createFileRoute("/admin/desa/peta")({
	component: () => {
		useDocumentTitle("Peta desa");
		return (
			<RequirePermission permission="village.manage">
				<MapPage />
			</RequirePermission>
		);
	},
});

const HEAD = {
	title: "Peta",
	description:
		"Lokasi kantor, data wilayah, batas, dan titik penting untuk peta di situs.",
};

const COORDINATE_COPY =
	"Isi lintang dan bujur dengan angka desimal, mis. -6,2088 dan 106,8456.";
const BORDERS = [
	{ key: "north", label: "Batas utara" },
	{ key: "east", label: "Batas timur" },
	{ key: "south", label: "Batas selatan" },
	{ key: "west", label: "Batas barat" },
] as const;

function MapPage() {
	const map = useGetVillageMap();

	if (map.isError) {
		return (
			<AdminPage {...HEAD}>
				<PageError>{messageFor(map.error.messageCode)}</PageError>
			</AdminPage>
		);
	}
	if (!map.data) {
		return (
			<AdminPage {...HEAD}>
				<PageLoading />
			</AdminPage>
		);
	}
	return <MapForm map={map.data} />;
}

function FieldRow({
	id,
	label,
	error,
	hint,
	children,
}: Readonly<{
	id: string;
	label: string;
	error?: string | null;
	hint?: string;
	children: ReactNode;
}>) {
	return (
		<Field>
			<FieldLabel htmlFor={id}>{label}</FieldLabel>
			{children}
			{hint ? (
				<p id={`${id}-hint`} className="text-sm/relaxed text-muted-foreground">
					{hint}
				</p>
			) : null}
			{error ? (
				<p
					id={`${id}-error`}
					role="alert"
					className="text-sm/relaxed text-destructive"
				>
					{error}
				</p>
			) : null}
		</Field>
	);
}

const text = (value: number | null | undefined, show: (n: number) => string) =>
	value === null || value === undefined ? "" : show(value);

type TokenBase = Readonly<{ updatedAt: string; fields: string }>;

// The stored values a stale-write token stands for: the ones this form edits.
const tokenBase = (map: MapData): TokenBase => ({
	updatedAt: map.updated_at,
	fields: JSON.stringify({ office: map.office ?? null, facts: map.facts }),
});

// After a boundary write, which bumps the token without touching the office
// or facts, keep the old token when those changed in the meantime.
const adoptToken = (current: TokenBase, fresh: MapData): TokenBase => {
	const next = tokenBase(fresh);
	return next.fields === current.fields ? next : current;
};

function MapForm({ map }: Readonly<{ map: MapData }>) {
	const queryClient = useQueryClient();
	const reorder = useReorderLandmarks();
	const [latitude, setLatitude] = useState(
		text(map.office?.latitude, formatCoordinate),
	);
	const [longitude, setLongitude] = useState(
		text(map.office?.longitude, formatCoordinate),
	);
	const [area, setArea] = useState(text(map.facts.area_m2, squareMetresToKm2));
	const [elevation, setElevation] = useState(
		text(map.facts.elevation_m, String),
	);
	const [distance, setDistance] = useState(
		text(map.facts.district_office_distance_m, metresToKm),
	);
	const [borders, setBorders] = useState({
		north: map.facts.borders?.north ?? "",
		east: map.facts.borders?.east ?? "",
		south: map.facts.borders?.south ?? "",
		west: map.facts.borders?.west ?? "",
	});
	const [errors, setErrors] = useState<Record<string, string>>({});
	const [draft, setDraft] = useState<LandmarkDraft | null>(null);
	const [picking, setPicking] = useState(false);
	const mapBox = useRef<HTMLDivElement>(null);
	const [boundaryBusy, setBoundaryBusy] = useState(false);
	// The stale-write token for the fields above, with the stored office and
	// facts it belongs to. It moves on with this form's own map saves. A
	// boundary write also bumps the token, so the form adopts the new one only
	// when the stored office and facts are still the ones it loaded; otherwise
	// another Administrator changed them, and the old token makes the next
	// save a stale write instead of a silent overwrite.
	const [base, setBase] = useState(() => tokenBase(map));

	const refresh = () =>
		queryClient.invalidateQueries({ queryKey: getGetVillageMapQueryKey() });

	const save = usePutVillageMap({
		mutation: {
			onSuccess: (saved) => {
				setErrors({});
				setBase(tokenBase(saved));
				queryClient.setQueryData(getGetVillageMapQueryKey(), saved);
				toast.success("Peta desa disimpan.");
			},
			onError: (error) => {
				const next: Record<string, string> = {};
				for (const item of error.problem?.errors ?? []) {
					next[item.field] ??= messageFor(item.code);
				}
				setErrors(next);
				toast.error(messageFor(error.messageCode));
			},
		},
	});

	const guard = useUnsavedGuard(
		{ latitude, longitude, area, elevation, distance, borders },
		base.fields,
	);

	const lat = parseCoordinate(latitude);
	const lng = parseCoordinate(longitude);
	const office: LatLng | null =
		lat !== null && lng !== null ? { latitude: lat, longitude: lng } : null;

	// The dialog gives way to the map, which stands far above the list.
	function startPicking() {
		setPicking(true);
		requestAnimationFrame(() =>
			mapBox.current?.scrollIntoView({ block: "center" }),
		);
	}

	function onPick(point: LatLng) {
		if (picking && draft) {
			setDraft({
				...draft,
				latitude: formatCoordinate(point.latitude),
				longitude: formatCoordinate(point.longitude),
			});
			setPicking(false);
			return;
		}
		setLatitude(formatCoordinate(point.latitude));
		setLongitude(formatCoordinate(point.longitude));
	}

	function submit() {
		const next: Record<string, string> = {};
		const blankOffice = latitude.trim() === "" && longitude.trim() === "";
		if (!blankOffice && office === null) next.office = COORDINATE_COPY;

		const areaM2 = area.trim() === "" ? null : km2ToSquareMetres(area);
		if (area.trim() !== "" && areaM2 === null) {
			next.area_m2 = "Isi dengan angka, paling banyak 2 desimal, mis. 7,86.";
		}
		const elevationM =
			elevation.trim() === "" ? null : parseDecimal(elevation, 0);
		if (elevation.trim() !== "" && elevationM === null) {
			next.elevation_m = "Isi dengan bilangan bulat, mis. 120.";
		}
		const distanceM = distance.trim() === "" ? null : kmToMetres(distance);
		if (distance.trim() !== "" && distanceM === null) {
			next.district_office_distance_m =
				"Isi dengan angka, paling banyak 1 desimal, mis. 4,5.";
		}
		setErrors(next);
		if (Object.keys(next).length > 0) return;

		const border = (value: string) =>
			value.trim() === "" ? null : value.trim();
		save.mutate({
			data: {
				office: blankOffice ? null : office,
				facts: {
					area_m2: areaM2,
					elevation_m: elevationM,
					district_office_distance_m: distanceM,
					borders: {
						north: border(borders.north),
						east: border(borders.east),
						south: border(borders.south),
						west: border(borders.west),
					},
				},
				updated_at: base.updatedAt,
			},
		});
	}

	async function moveLandmark(from: number, to: number) {
		const ids = move(
			map.landmarks.map((l) => l.id),
			from,
			to,
		);
		try {
			await reorder.mutateAsync({ data: { ids } });
		} catch (error) {
			toast.error(errorMessage(error));
		}
		await refresh();
	}

	function edit(landmark: Landmark) {
		setDraft({
			id: landmark.id,
			name: landmark.name,
			category: landmark.category,
			latitude: formatCoordinate(landmark.latitude),
			longitude: formatCoordinate(landmark.longitude),
		});
	}

	return (
		<AdminPage {...HEAD}>
			<form
				className="flex flex-col gap-5"
				noValidate
				onSubmit={(event) => {
					event.preventDefault();
					submit();
				}}
			>
				<FormSection
					title="Lokasi kantor desa"
					description={
						picking
							? "Klik peta untuk memilih lokasi titik penting."
							: "Klik peta untuk memindahkan lokasi kantor desa."
					}
				>
					{picking ? (
						<div
							role="status"
							className="flex flex-wrap items-center justify-between gap-3 rounded-lg bg-warning-tint px-4 py-3 font-medium text-warning"
						>
							Klik peta di tempat {draft?.name.trim() || "titik penting"}{" "}
							berada.
							<Button
								type="button"
								variant="outline"
								size="sm"
								onClick={() => setPicking(false)}
							>
								Batal memilih di peta
							</Button>
						</div>
					) : null}
					<div
						ref={mapBox}
						className={
							picking ? "rounded-lg ring-3 ring-warning/60" : undefined
						}
					>
						<VillageMap
							label="Peta desa"
							tile={map.tile}
							office={office}
							landmarks={map.landmarks}
							boundary={map.boundary ?? null}
							onPick={onPick}
						/>
					</div>
					<div className="grid gap-3 sm:grid-cols-2">
						<FieldRow
							id="office-latitude"
							label="Lintang"
							error={errors.office}
						>
							<Input
								id="office-latitude"
								autoComplete="off"
								value={latitude}
								aria-invalid={errors.office ? true : undefined}
								aria-describedby="office-latitude-error"
								onChange={(event) => setLatitude(event.target.value)}
							/>
						</FieldRow>
						<FieldRow id="office-longitude" label="Bujur">
							<Input
								id="office-longitude"
								autoComplete="off"
								value={longitude}
								aria-invalid={errors.office ? true : undefined}
								onChange={(event) => setLongitude(event.target.value)}
							/>
						</FieldRow>
					</div>
				</FormSection>

				<FormSection
					title="Data wilayah"
					description="Angka yang tampil di profil desa. Boleh dikosongkan."
				>
					<div className="grid gap-4 sm:grid-cols-2">
						<FieldRow
							id="facts-area"
							label="Luas wilayah (km²)"
							error={errors.area_m2}
						>
							<Input
								id="facts-area"
								autoComplete="off"
								inputMode="decimal"
								value={area}
								onChange={(event) => setArea(event.target.value)}
							/>
						</FieldRow>
						<FieldRow
							id="facts-elevation"
							label="Ketinggian (mdpl)"
							error={errors.elevation_m}
						>
							<Input
								id="facts-elevation"
								autoComplete="off"
								value={elevation}
								onChange={(event) => setElevation(event.target.value)}
							/>
						</FieldRow>
						<FieldRow
							id="facts-distance"
							label="Jarak ke kantor kecamatan (km)"
							error={errors.district_office_distance_m}
						>
							<Input
								id="facts-distance"
								autoComplete="off"
								inputMode="decimal"
								value={distance}
								onChange={(event) => setDistance(event.target.value)}
							/>
						</FieldRow>
						<div className="hidden sm:block" />
						{BORDERS.map(({ key, label }) => (
							<FieldRow
								key={key}
								id={`facts-${key}`}
								label={label}
								error={errors[`borders.${key}`]}
							>
								<Input
									id={`facts-${key}`}
									autoComplete="off"
									value={borders[key]}
									onChange={(event) =>
										setBorders({ ...borders, [key]: event.target.value })
									}
								/>
							</FieldRow>
						))}
					</div>
				</FormSection>

				{/* Ends with the form: what follows saves by itself. */}
				<FormBar className="mb-0 md:mb-0">
					<Button type="submit" disabled={save.isPending || boundaryBusy}>
						{save.isPending ? "Menyimpan…" : "Simpan"}
					</Button>
				</FormBar>
			</form>

			{guard}

			<BoundaryCard
				hasBoundary={map.boundary !== null && map.boundary !== undefined}
				onBusy={setBoundaryBusy}
				onSaved={(saved) => {
					setBase((current) => adoptToken(current, saved));
					queryClient.setQueryData(getGetVillageMapQueryKey(), saved);
				}}
				onDeleted={async () => {
					// The delete answers 204, so the new token comes from a fresh read.
					const fresh = await queryClient.fetchQuery({
						queryKey: getGetVillageMapQueryKey(),
						queryFn: ({ signal }) => getVillageMap({ signal }),
						staleTime: 0,
					});
					setBase((current) => adoptToken(current, fresh));
				}}
			/>

			<LandmarksCard
				landmarks={map.landmarks}
				onAdd={() => setDraft({ ...EMPTY_DRAFT })}
				onEdit={edit}
				onMove={(from, to) => void moveLandmark(from, to)}
				onChanged={refresh}
			/>
			<LandmarkDialog
				draft={draft}
				open={!picking}
				onChange={(patch) => setDraft((d) => (d ? { ...d, ...patch } : d))}
				onPickOnMap={startPicking}
				onClose={() => {
					setDraft(null);
					setPicking(false);
				}}
				onSaved={refresh}
			/>
		</AdminPage>
	);
}
