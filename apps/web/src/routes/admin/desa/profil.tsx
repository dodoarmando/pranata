import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { Trash2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { OrderButtons } from "@/admin/order-buttons";
import { RequirePermission } from "@/admin/require-permission";
import { errorCode } from "@/api/fetcher";
import type { MediaRef, Profile } from "@/api/generated/model";
import {
	getGetVillageProfileQueryKey,
	getVillageProfile,
	useGetVillageProfile,
	usePutVillageProfile,
} from "@/api/generated/village/village";
import { ImageUpload } from "@/components/image-upload";
import { RichTextEditor } from "@/components/rich-text-editor";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { messageFor } from "@/lib/errors";
import { useLocalDraft } from "@/lib/local-draft";
import { pickVariant } from "@/lib/media";
import { move } from "@/lib/reorder";
import { asDoc, isEmptyDoc, type RichTextDoc } from "@/lib/rich-text";

const MISSIONS_MAX = 20;

interface MissionDraft {
	key: number;
	text: string;
}

/** The years as typed, or `null` when both are blank; `undefined` when they are not a valid pair of years. */
function periodFrom(
	start: string,
	end: string,
): { start: number; end: number } | null | undefined {
	const from = start.trim();
	const to = end.trim();
	if (from === "" && to === "") return null;
	const year = /^\d{4}$/;
	if (!year.test(from) || !year.test(to)) return undefined;
	return { start: Number(from), end: Number(to) };
}

// Everything the form edits, in the shape kept as a local draft.
interface ProfileFields {
	overview: RichTextDoc | null;
	hero: MediaRef | null;
	vision: string;
	missions: string[];
	periodStart: string;
	periodEnd: string;
}

function fieldsOf(profile: Profile): ProfileFields {
	return {
		overview: asDoc(profile.overview),
		hero: profile.hero ?? null,
		vision: profile.vision ?? "",
		missions: [...profile.missions],
		periodStart: profile.rpjmdes ? String(profile.rpjmdes.start) : "",
		periodEnd: profile.rpjmdes ? String(profile.rpjmdes.end) : "",
	};
}

const DRAFT_KEY = "pranata:draft:profil:desa";

function formatSavedAt(iso: string): string {
	return new Intl.DateTimeFormat("id-ID", {
		dateStyle: "medium",
		timeStyle: "short",
	}).format(new Date(iso));
}

export const Route = createFileRoute("/admin/desa/profil")({
	head: () => ({ meta: [{ title: "Profil desa · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="village.manage">
			<ProfilePage />
		</RequirePermission>
	),
});

function ProfilePage() {
	const profile = useGetVillageProfile();

	if (profile.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(profile.error.messageCode)}
			</p>
		);
	}
	if (!profile.data) {
		return (
			<div className="mx-auto flex max-w-3xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
		);
	}
	return <ProfileForm profile={profile.data} />;
}

function ProfileForm({ profile }: Readonly<{ profile: Profile }>) {
	const queryClient = useQueryClient();
	const [overview, setOverview] = useState<RichTextDoc | null>(() =>
		asDoc(profile.overview),
	);
	const [hero, setHero] = useState<MediaRef | null>(profile.hero ?? null);
	const nextKey = useRef(0);
	const draftsFrom = (texts: readonly string[]): MissionDraft[] =>
		texts.map((text) => ({ key: nextKey.current++, text }));
	const [vision, setVision] = useState(profile.vision ?? "");
	const [missions, setMissions] = useState<MissionDraft[]>(() =>
		draftsFrom(profile.missions),
	);
	const [periodStart, setPeriodStart] = useState(
		profile.rpjmdes ? String(profile.rpjmdes.start) : "",
	);
	const [periodEnd, setPeriodEnd] = useState(
		profile.rpjmdes ? String(profile.rpjmdes.end) : "",
	);
	const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
	const [stale, setStale] = useState(false);
	const [reloading, setReloading] = useState(false);
	// Bumped to remount the editor when local edits are discarded.
	const [editorKey, setEditorKey] = useState(0);
	// Opaque concurrency token: sent back exactly as received, never parsed.
	const [updatedAt, setUpdatedAt] = useState(profile.updated_at);
	const fields = useMemo<ProfileFields>(
		() => ({
			overview,
			hero,
			vision,
			missions: missions.map((mission) => mission.text),
			periodStart,
			periodEnd,
		}),
		[overview, hero, vision, missions, periodStart, periodEnd],
	);
	// What the server holds, to tell whether there is anything unsaved.
	const [saved, setSaved] = useState(() => JSON.stringify(fieldsOf(profile)));
	const submitted = useRef(saved);
	const dirty = JSON.stringify(fields) !== saved;
	const draft = useLocalDraft(DRAFT_KEY, fields, updatedAt, dirty);
	const save = usePutVillageProfile({
		mutation: {
			onSuccess: (saved) => {
				setSaved(submitted.current);
				setUpdatedAt(saved.updated_at);
				setStale(false);
				setFieldErrors({});
				queryClient.setQueryData(getGetVillageProfileQueryKey(), saved);
				toast.success("Profil desa disimpan.");
			},
			onError: (error) => {
				if (error.code === "stale_write") setStale(true);
				const next: Record<string, string> = {};
				for (const item of error.problem?.errors ?? []) {
					next[item.field] ??= messageFor(item.code);
				}
				setFieldErrors(next);
				toast.error(messageFor(error.messageCode));
			},
		},
	});

	const period = periodFrom(periodStart, periodEnd);
	const periodError =
		period === undefined
			? messageFor("period_invalid")
			: (fieldErrors.rpjmdes ?? null);

	const submit = useCallback(() => {
		if (period === undefined) return;
		submitted.current = JSON.stringify(fields);
		save.mutate({
			data: {
				overview: overview && !isEmptyDoc(overview) ? { ...overview } : null,
				hero_asset_id: hero?.id ?? null,
				vision: vision.trim() === "" ? null : vision,
				// A row added but left blank is dropped rather than refused.
				missions: missions
					.map((mission) => mission.text)
					.filter((text) => text.trim() !== ""),
				rpjmdes: period,
				updated_at: updatedAt,
			},
		});
	}, [
		save.mutate,
		fields,
		overview,
		hero,
		vision,
		missions,
		period,
		updatedAt,
	]);

	// Ctrl/Cmd+S saves, like most editors.
	useEffect(() => {
		const onKey = (event: KeyboardEvent) => {
			if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
				event.preventDefault();
				if (!save.isPending) submit();
			}
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [submit, save.isPending]);

	// After a 409: fetch what is live now, then either keep the local edits
	// (adopting only the new token) or replace them with the latest data.
	async function reload(keepEdits: boolean) {
		setReloading(true);
		try {
			const latest = await getVillageProfile();
			queryClient.setQueryData(getGetVillageProfileQueryKey(), latest);
			setUpdatedAt(latest.updated_at);
			setSaved(JSON.stringify(fieldsOf(latest)));
			if (!keepEdits) {
				setOverview(asDoc(latest.overview));
				setHero(latest.hero ?? null);
				setVision(latest.vision ?? "");
				setMissions(draftsFrom(latest.missions));
				setPeriodStart(latest.rpjmdes ? String(latest.rpjmdes.start) : "");
				setPeriodEnd(latest.rpjmdes ? String(latest.rpjmdes.end) : "");
				setFieldErrors({});
				setEditorKey((k) => k + 1);
			}
			setStale(false);
			toast.success(
				keepEdits
					? "Data terbaru dimuat. Perubahan Anda dipertahankan."
					: "Data terbaru dimuat.",
			);
		} catch (error) {
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		} finally {
			setReloading(false);
		}
	}

	function restoreDraft() {
		const restored = draft.restore();
		setOverview(restored.overview);
		setHero(restored.hero);
		setVision(restored.vision);
		setMissions(draftsFrom(restored.missions));
		setPeriodStart(restored.periodStart);
		setPeriodEnd(restored.periodEnd);
		setFieldErrors({});
		setEditorKey((k) => k + 1);
	}

	const heroVariant = hero ? pickVariant(hero.variants) : undefined;

	return (
		<div className="mx-auto flex max-w-3xl flex-col gap-4">
			<div>
				<h2 className="text-xl font-semibold">Profil desa</h2>
				<p className="text-sm text-muted-foreground">
					Perubahan langsung tampil di beranda situs saat disimpan.
				</p>
			</div>

			{draft.pending ? (
				<div
					role="status"
					className="flex flex-col gap-3 rounded-lg border bg-muted/40 p-3 text-sm sm:flex-row sm:items-center sm:justify-between"
				>
					<p>
						Ada perubahan yang belum tersimpan dari{" "}
						{formatSavedAt(draft.pending.savedAt)}.
					</p>
					<div className="flex gap-2">
						<Button type="button" size="sm" onClick={restoreDraft}>
							Pulihkan
						</Button>
						<Button
							type="button"
							size="sm"
							variant="outline"
							onClick={draft.discard}
						>
							Buang
						</Button>
					</div>
				</div>
			) : null}

			<Card>
				<CardHeader>
					<CardTitle>Gambaran umum</CardTitle>
					<CardDescription>
						Pengantar singkat tentang desa di beranda situs.
					</CardDescription>
				</CardHeader>
				<CardContent>
					<RichTextEditor
						key={editorKey}
						value={overview}
						onChange={setOverview}
						label="Gambaran umum"
					/>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Visi &amp; misi</CardTitle>
					<CardDescription>
						Tampil di halaman profil desa. Urutan misi mengikuti daftar di
						bawah.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-6">
					<div className="flex flex-col gap-2">
						<Label htmlFor="visi">Visi</Label>
						<Textarea
							id="visi"
							name="vision"
							value={vision}
							aria-invalid={fieldErrors.vision ? true : undefined}
							aria-describedby="visi-error"
							onChange={(event) => setVision(event.target.value)}
						/>
						<p
							id="visi-error"
							role={fieldErrors.vision ? "alert" : undefined}
							className="text-sm text-destructive empty:hidden"
						>
							{fieldErrors.vision}
						</p>
					</div>

					<fieldset className="flex flex-col gap-2">
						<legend className="mb-2 text-sm font-medium">Misi</legend>
						{missions.length === 0 ? (
							<p className="text-sm text-muted-foreground">Belum ada misi.</p>
						) : (
							<ol className="flex flex-col gap-2">
								{missions.map((mission, index) => (
									<li key={mission.key} className="flex items-center gap-1">
										<span
											aria-hidden="true"
											className="w-6 shrink-0 text-right text-sm text-muted-foreground"
										>
											{index + 1}.
										</span>
										<Input
											aria-label={`Misi ${index + 1}`}
											value={mission.text}
											onChange={(event) =>
												setMissions((all) =>
													all.map((item) =>
														item.key === mission.key
															? { ...item, text: event.target.value }
															: item,
													),
												)
											}
										/>
										<OrderButtons
											index={index}
											count={missions.length}
											label={`misi ${index + 1}`}
											onMove={(to) =>
												setMissions((all) => move(all, index, to))
											}
										/>
										<Button
											type="button"
											variant="ghost"
											size="icon"
											aria-label={`Hapus misi ${index + 1}`}
											onClick={() =>
												setMissions((all) =>
													all.filter((item) => item.key !== mission.key),
												)
											}
										>
											<Trash2 aria-hidden="true" />
										</Button>
									</li>
								))}
							</ol>
						)}
						{fieldErrors.missions ? (
							<p role="alert" className="text-sm text-destructive">
								{fieldErrors.missions}
							</p>
						) : null}
						<div>
							<Button
								type="button"
								variant="outline"
								disabled={missions.length >= MISSIONS_MAX}
								onClick={() =>
									setMissions((all) => [
										...all,
										{ key: nextKey.current++, text: "" },
									])
								}
							>
								Tambah misi
							</Button>
						</div>
					</fieldset>

					<fieldset className="flex flex-col gap-2">
						<legend className="mb-2 text-sm font-medium">
							Periode RPJMDes
						</legend>
						<div className="flex flex-wrap items-center gap-3">
							<Label htmlFor="rpjmdes-mulai">Mulai</Label>
							<Input
								id="rpjmdes-mulai"
								name="rpjmdes_start"
								inputMode="numeric"
								autoComplete="off"
								placeholder="2025"
								className="w-28"
								value={periodStart}
								aria-invalid={periodError ? true : undefined}
								aria-describedby="rpjmdes-error"
								onChange={(event) => setPeriodStart(event.target.value)}
							/>
							<Label htmlFor="rpjmdes-selesai">Selesai</Label>
							<Input
								id="rpjmdes-selesai"
								name="rpjmdes_end"
								inputMode="numeric"
								autoComplete="off"
								placeholder="2030"
								className="w-28"
								value={periodEnd}
								aria-invalid={periodError ? true : undefined}
								aria-describedby="rpjmdes-error"
								onChange={(event) => setPeriodEnd(event.target.value)}
							/>
						</div>
						<p
							id="rpjmdes-error"
							role={periodError ? "alert" : undefined}
							className="text-sm text-destructive empty:hidden"
						>
							{periodError}
						</p>
					</fieldset>
				</CardContent>
			</Card>

			<Card>
				<CardHeader>
					<CardTitle>Foto hero</CardTitle>
					<CardDescription>
						Foto besar di bagian atas beranda. JPEG, PNG, atau WebP.
					</CardDescription>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					{heroVariant ? (
						<img
							src={heroVariant.url}
							alt="Foto hero saat ini"
							className="max-h-64 w-full rounded-lg object-cover"
						/>
					) : (
						<p className="text-sm text-muted-foreground">
							Belum ada foto hero.
						</p>
					)}
					<ImageUpload
						multiple={false}
						label={hero ? "Ganti foto hero" : "Unggah foto hero"}
						onUploaded={(asset) =>
							setHero({ id: asset.id, variants: asset.variants })
						}
					/>
					{hero ? (
						<div>
							<Button
								type="button"
								variant="ghost"
								size="sm"
								onClick={() => setHero(null)}
							>
								Hapus foto hero
							</Button>
						</div>
					) : null}
				</CardContent>
			</Card>

			{stale ? (
				<div
					role="alert"
					className="flex flex-col gap-3 rounded-lg border border-destructive/40 bg-destructive/5 p-3 text-sm"
				>
					<p>
						Profil desa sudah diubah orang lain sejak Anda membukanya. Pilih
						cara melanjutkan.
					</p>
					<div className="flex flex-wrap gap-2">
						<Button
							type="button"
							variant="outline"
							disabled={reloading}
							onClick={() => void reload(true)}
						>
							Muat ulang data terbaru dan pertahankan perubahan saya
						</Button>
						<Button
							type="button"
							variant="outline"
							disabled={reloading}
							onClick={() => void reload(false)}
						>
							Muat ulang data terbaru dan buang perubahan saya
						</Button>
					</div>
				</div>
			) : null}

			<div className="sticky bottom-0 -mx-4 border-t bg-background/95 p-3 backdrop-blur md:static md:mx-0 md:border-0 md:bg-transparent md:p-0">
				<Button
					type="button"
					size="lg"
					disabled={save.isPending || stale || period === undefined}
					onClick={submit}
				>
					{save.isPending ? "Menyimpan…" : "Simpan"}
				</Button>
			</div>
		</div>
	);
}
