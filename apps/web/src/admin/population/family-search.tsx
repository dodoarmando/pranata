import { useQuery } from "@tanstack/react-query";
import { useEffect, useId, useState } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { PlaceName } from "@/admin/population/facts";
import type { FamilyRow } from "@/api/generated/model";
import {
	getSearchFamiliesUrl,
	searchFamilies,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { formatCount } from "@/lib/format-count";

const TYPING_DELAY_MS = 300;
// More would leave the screen of a phone.
const SHOWN = 5;

const focusOnMount = (element: HTMLElement | null) => element?.focus();

/** "Sutrisno", and under it where they live. */
export function FamilySummary({ family }: Readonly<{ family: FamilyRow }>) {
	return (
		<span className="grid min-w-0 gap-0.5 text-left">
			<span className="font-medium wrap-anywhere">
				{family.head_name ?? "Belum ada kepala keluarga"}
			</span>
			{family.matched_member ? (
				<span className="wrap-anywhere">Anggota: {family.matched_member}</span>
			) : null}
			<span className="text-muted-foreground wrap-anywhere">
				{`${family.members} jiwa · `}
				{family.address ? `${family.address}, ` : null}
				<PlaceName place={family.place} />
			</span>
		</span>
	);
}

/** Finds one Family by any of its people or by a number, and chooses it. */
export function FamilyPicker({
	label,
	except = [],
	onChoose,
}: Readonly<{
	label: string;
	// Those that cannot be chosen.
	except?: readonly string[];
	onChoose: (family: FamilyRow) => void;
}>) {
	const id = useId();
	const [typed, setTyped] = useState("");
	const [text, setText] = useState("");
	useEffect(() => {
		const timer = setTimeout(() => setText(typed.trim()), TYPING_DELAY_MS);
		return () => clearTimeout(timer);
	}, [typed]);
	const search = { filter: { text }, page: 1 };
	const found = useQuery({
		queryKey: [getSearchFamiliesUrl(), search],
		queryFn: ({ signal }) => searchFamilies(search, { signal }),
		enabled: text !== "",
	});
	const families = found.data?.families.filter(
		(one) => !except.includes(one.id),
	);
	const total = (found.data?.total ?? 0) - (found.data?.families.length ?? 0);
	const others = total + (families?.length ?? 0);
	return (
		<div className="grid gap-3">
			<Field>
				<FieldLabel htmlFor={`${id}-search`}>{label}</FieldLabel>
				<Input
					id={`${id}-search`}
					ref={focusOnMount}
					type="search"
					placeholder="Nama anggota, NIK, atau nomor KK"
					autoComplete="off"
					spellCheck={false}
					maxLength={100}
					value={typed}
					onChange={(event) => setTyped(event.target.value)}
					onKeyDown={(event) => {
						// There is nothing to send before a Family is chosen.
						if (event.key === "Enter") event.preventDefault();
					}}
				/>
			</Field>
			{found.isError ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{errorMessage(found.error)}
				</p>
			) : null}
			{families ? (
				families.length === 0 ? (
					<p role="status" className="text-sm/relaxed text-muted-foreground">
						{except.length > 0
							? "Tidak ada keluarga lain yang cocok."
							: "Tidak ada keluarga yang cocok."}
					</p>
				) : (
					<ul className="divide-y rounded-lg border">
						{families.slice(0, SHOWN).map((family) => (
							<li key={family.id}>
								<Button
									type="button"
									variant="ghost"
									className="h-auto w-full justify-start rounded-none px-3 py-2 font-normal whitespace-normal"
									onClick={() => onChoose(family)}
								>
									<FamilySummary family={family} />
								</Button>
							</li>
						))}
					</ul>
				)
			) : null}
			{others > SHOWN ? (
				<p className="text-sm/relaxed text-muted-foreground">
					{formatCount(others)} keluarga cocok. Ketik nama lebih lengkap kalau
					yang dicari belum tampak.
				</p>
			) : null}
		</div>
	);
}
