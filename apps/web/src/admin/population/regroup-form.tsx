import { PlusIcon } from "lucide-react";
import { useState } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { FormSection, PageError, PageLoading } from "@/admin/page";
import { CardFields } from "@/admin/population/card-fields";
import { ChangeDate, ListField } from "@/admin/population/change-fields";
import { ChangeForm } from "@/admin/population/change-form";
import {
	headerInput,
	headerProblem,
	isActive,
	NO_HEAD,
} from "@/admin/population/event-draft";
import { headOf, useToday } from "@/admin/population/facts";
import { emptyDraft } from "@/admin/population/family-draft";
import { FamilyPicker } from "@/admin/population/family-search";
import { WithLists } from "@/admin/population/lists";
import { NewHeadFields } from "@/admin/population/new-head-fields";
import { PeopleChoice } from "@/admin/population/people-choice";
import {
	goingFrom,
	headless,
	moverOf,
	needsHead,
	newHeadsInput,
	type RegroupDraft,
	regroupProblems,
	regroupTarget,
	toMovers,
} from "@/admin/population/regroup-draft";
import { useChangeForm } from "@/admin/population/use-change-form";
import { cardQuery, useLookup } from "@/admin/population/use-lookup";
import {
	FamilyBox,
	FamilySection,
	type OfFamily,
	useAfterChange,
	useFamilies,
	WithFamily,
} from "@/admin/population/with-family";
import type {
	FamilyDetail,
	PopulationLists,
	RegroupInput,
	Relationship,
} from "@/api/generated/model";
import { regroupFamilies } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { messageFor } from "@/lib/errors";

interface Props {
	/** The first Family that somebody leaves. */
	family?: string;
	/** Who is chosen at first. */
	resident?: string;
}

/**
 * Members of one or more Families form a new one, as after a marriage, or join
 * another one (D-73).
 */
export function RegroupForm({ family, resident }: Readonly<Props>) {
	return (
		<WithFamily id={family}>
			{(of) => (
				<WithLists>
					{(lists) => <Form {...of} resident={resident} lists={lists} />}
				</WithLists>
			)}
		</WithFamily>
	);
}

function Form({
	family,
	readAgain,
	resident,
	lists,
}: Readonly<OfFamily & Pick<Props, "resident"> & { lists: PopulationLists }>) {
	const today = useToday();
	const { toFamily, toChange } = useAfterChange();
	const [movers, setMovers] = useState<RegroupDraft["movers"]>(
		resident ? { [resident]: "" } : {},
	);
	const [newHeads, setNewHeads] = useState<RegroupDraft["newHeads"]>({});
	const [card, setCard] = useState(() => emptyDraft(""));
	// The other Families that somebody leaves, and the one they join.
	const [otherIds, setOtherIds] = useState<readonly string[]>([]);
	const [toNew, setToNew] = useState(true);
	const [targetId, setTargetId] = useState<string | null>(null);
	const others = useFamilies(otherIds);
	const joined = useFamilies(targetId ? [targetId] : []);
	const target = joined.families[0] ?? null;
	const sources = [family, ...others.families];
	const lookup = useLookup(card.id);
	const draft: RegroupDraft = { movers, card, newHeads };
	const left = sources.filter((source) => goingFrom(source, movers).length > 0);

	const of = useChangeForm<RegroupInput>({
		draft: [
			draft.movers,
			draft.newHeads,
			[card.card_number, card.address, card.rt_id],
			otherIds,
			toNew,
			targetId,
		],
		read: (header) => ({
			input: {
				header: headerInput(header),
				target: regroupTarget(card, target),
				movers: toMovers(sources, movers),
				sources: left.map(({ id, updated_at }) => ({
					family: id,
					updated_at,
				})),
				new_heads: newHeadsInput(sources, draft).input,
			},
			errors: {
				...headerProblem(
					header,
					today,
					sources.flatMap((source) => goingFrom(source, movers)),
				),
				...regroupProblems(sources, draft, target),
				...(toNew || target ? {} : { target: "required" }),
			},
		}),
		record: regroupFamilies,
		readAgain: () =>
			Promise.all([readAgain(), others.readAgain(), joined.readAgain()]),
		done: "Pindah keluarga dicatat.",
		onSaved: () => toFamily(target?.id ?? card.id),
		onSavedEarlier: toChange,
		about: (field, input) => moverOf(field, input.movers, sources),
		onRefused: () => lookup.look(cardQuery(card.card_number), true),
	});
	const { errors, setError } = of;

	/** Sets who goes from one Family; the others stay as they are. */
	function choose(source: FamilyDetail, ids: readonly string[]) {
		const own = new Set(source.members.map(({ id }) => id));
		setMovers((all) => ({
			...Object.fromEntries(Object.entries(all).filter(([id]) => !own.has(id))),
			...Object.fromEntries(ids.map((id) => [id, all[id] ?? ""])),
		}));
		setError("residents", null);
		setError("movers", null);
	}

	function join(id: string | null) {
		setToNew(false);
		setTargetId(id);
		setError("target", null);
		setError("movers", null);
	}

	const relationships = lists.relationship.filter(
		({ value }) => value !== "head" || needsHead(target),
	);
	return (
		<ChangeForm of={of}>
			<FamilySection
				family={family}
				description="Keluarga yang ditinggalkan, seluruhnya atau sebagian."
			/>
			<FormSection
				title="Siapa yang pindah"
				description="Untuk pernikahan, tambahkan juga keluarga pasangannya."
			>
				{sources.map((source, index) => (
					<div key={source.id} className="grid gap-2">
						<PeopleChoice
							legend={`Dari keluarga ${headOf(source)}`}
							members={source.members.filter(isActive)}
							lists={lists}
							chosen={goingFrom(source, movers).map(({ id }) => id)}
							error={
								errors.residents && index === 0
									? "Pilih siapa yang pindah."
									: undefined
							}
							onChange={(ids) => choose(source, ids)}
						/>
						{index > 0 ? (
							<Button
								type="button"
								variant="outline"
								size="sm"
								className="justify-self-start"
								onClick={() => {
									choose(source, []);
									setOtherIds(otherIds.filter((id) => id !== source.id));
								}}
							>
								Lepaskan keluarga {headOf(source)}
							</Button>
						) : null}
					</div>
				))}
				{others.loading ? <PageLoading /> : null}
				{others.error ? (
					<PageError>{errorMessage(others.error)}</PageError>
				) : null}
				<AddFamily
					except={[family.id, ...otherIds, ...(targetId ? [targetId] : [])]}
					onChoose={(id) => setOtherIds([...otherIds, id])}
				/>
			</FormSection>

			<FormSection title="Keluarga tujuan">
				<ListField
					name="target"
					label="Pindah ke"
					value={toNew ? "new" : "existing"}
					options={[
						{ value: "new", label: "Keluarga baru" },
						{ value: "existing", label: "Keluarga yang sudah ada" },
					]}
					onChange={(kind) => {
						join(null);
						setToNew(kind === "new");
					}}
				/>
				{toNew ? (
					<CardFields
						draft={card}
						setDraft={setCard}
						rt={{}}
						counted={false}
						ofEmptied={(match) => (
							<Button
								type="button"
								variant="outline"
								size="sm"
								onClick={() => join(match.family.id)}
							>
								Pakai keluarga itu
							</Button>
						)}
						errors={errors}
						setError={setError}
						lookup={lookup}
					/>
				) : target ? (
					<FamilyBox family={target}>
						<Button
							type="button"
							variant="outline"
							size="sm"
							onClick={() => join(null)}
						>
							Ganti
						</Button>
					</FamilyBox>
				) : joined.loading ? (
					<PageLoading />
				) : (
					<FamilyPicker
						label="Cari keluarga tujuan"
						except={[family.id, ...otherIds]}
						onChoose={({ id }) => join(id)}
					/>
				)}
				{joined.error ? (
					<PageError>{errorMessage(joined.error)}</PageError>
				) : null}
				{errors.target ? (
					<PageError>Pilih keluarga tujuannya.</PageError>
				) : null}
				<ChangeDate of={of} label="Tanggal perubahan" what="Perubahan" />
			</FormSection>

			{left.length > 0 ? (
				<FormSection
					title="Hubungan di keluarga tujuan"
					description="Hubungan setiap orang dengan kepala keluarga di sana."
				>
					{errors.movers ? (
						<PageError>{messageFor(errors.movers)}</PageError>
					) : null}
					<div className="grid gap-4 sm:grid-cols-2">
						{sources
							.flatMap((source) => goingFrom(source, movers))
							.map(({ id, name }) => (
								<ListField
									key={id}
									name={`movers.${id}`}
									label={`Hubungan ${name}`}
									none="Pilih hubungan"
									value={movers[id] ?? ""}
									error={errors[`movers.${id}`]}
									options={relationships}
									onChange={(value) => {
										setMovers({
											...movers,
											[id]: value as Relationship | "",
										});
										setError(`movers.${id}`, null);
										setError("movers", null);
									}}
								/>
							))}
					</div>
				</FormSection>
			) : null}
			{headless(sources, movers).map((source, index) => (
				<NewHeadFields
					key={source.id}
					family={source}
					going={Object.keys(movers)}
					draft={newHeads[source.id] ?? NO_HEAD}
					setDraft={(next) =>
						setNewHeads((all) => ({ ...all, [source.id]: next }))
					}
					of={of}
					field={`new_heads.${index}`}
					lists={lists}
				/>
			))}
		</ChangeForm>
	);
}

/** "Tambah dari keluarga lain", which finds it first. */
function AddFamily({
	except,
	onChoose,
}: Readonly<{ except: readonly string[]; onChoose: (id: string) => void }>) {
	const [open, setOpen] = useState(false);
	if (!open) {
		return (
			<Button
				type="button"
				variant="outline"
				className="justify-self-start self-start"
				onClick={() => setOpen(true)}
			>
				<PlusIcon data-icon="inline-start" />
				Tambah dari keluarga lain
			</Button>
		);
	}
	return (
		<div className="grid justify-items-start gap-3 *:w-full">
			<FamilyPicker
				label="Cari keluarga lain"
				except={except}
				onChoose={({ id }) => {
					onChoose(id);
					setOpen(false);
				}}
			/>
			<Button
				type="button"
				variant="ghost"
				className="w-fit"
				onClick={() => setOpen(false)}
			>
				Tidak jadi
			</Button>
		</div>
	);
}
