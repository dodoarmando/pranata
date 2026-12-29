import { useQuery } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { FormSection, PageError, PageLoading } from "@/admin/page";
import { isActive } from "@/admin/population/event-draft";
import { headOf, PlaceName } from "@/admin/population/facts";
import { FamilyPicker } from "@/admin/population/family-search";
import { leaveForm } from "@/admin/unsaved-guard";
import type { ChangeDetail, FamilyDetail } from "@/api/generated/model";
import {
	getFamily,
	getGetFamilyUrl,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";

export interface OfFamily {
	/** As the form read it: it is not read again behind the User's back. */
	family: FamilyDetail;
	readAgain: () => Promise<unknown>;
}

/** The Family a form is about, chosen first when the address names none. */
export function WithFamily({
	id,
	mayBeEmpty = false,
	children,
}: Readonly<{
	id: string | undefined;
	/** Whether something can be recorded of a Family nobody lives in. */
	mayBeEmpty?: boolean;
	children: (of: OfFamily) => ReactNode;
}>) {
	return id ? (
		<Pinned key={id} id={id} mayBeEmpty={mayBeEmpty}>
			{children}
		</Pinned>
	) : (
		<ChooseFamily />
	);
}

/** Puts another Family, or none, into the address of the form. */
function useChooseFamily() {
	const navigate = useNavigate();
	return (keluarga: string | undefined) =>
		// Going back leads out of the form, which asks first.
		void navigate({
			to: ".",
			search: keluarga ? { keluarga } : {},
			replace: true,
		});
}

export function ChooseFamily() {
	const choose = useChooseFamily();
	return (
		<div className="max-w-xl">
			<FamilyPicker
				label="Cari keluarganya"
				onChoose={(family) => choose(family.id)}
			/>
		</div>
	);
}

function Pinned({
	id,
	mayBeEmpty,
	children,
}: Readonly<{
	id: string;
	mayBeEmpty: boolean;
	children: (of: OfFamily) => ReactNode;
}>) {
	const { data, error, isFetching, refetch } = useQuery({
		queryKey: [getGetFamilyUrl(id), "form"],
		queryFn: ({ signal }) => getFamily(id, { signal }),
		staleTime: Number.POSITIVE_INFINITY,
		gcTime: 0,
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	});
	if (!data) {
		return error && !isFetching ? (
			<PageError>{errorMessage(error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	if (!mayBeEmpty && !data.members.some(isActive)) {
		return (
			<>
				<p className="text-sm/relaxed">
					Tidak ada lagi yang tinggal di keluarga ini. Pilih keluarga lain.
				</p>
				<ChooseFamily />
			</>
		);
	}
	return children({
		family: data,
		readAgain: () => refetch({ throwOnError: true }),
	});
}

/** Whose Family the form is about, and the way to another one. */
export function FamilySection({
	family,
	description,
}: Readonly<{ family: FamilyDetail; description?: string }>) {
	const choose = useChooseFamily();
	const people = family.members.filter(isActive).length;
	return (
		<FormSection title="Keluarga" description={description}>
			<div className="flex items-start justify-between gap-3 rounded-lg border bg-card p-3 text-sm/relaxed">
				<span className="grid min-w-0 gap-0.5">
					<span className="font-medium wrap-anywhere">
						{headOf(family) ?? "Belum ada kepala keluarga"}
					</span>
					<span className="text-muted-foreground wrap-anywhere">
						{`${people} jiwa · `}
						{family.address ? `${family.address}, ` : null}
						<PlaceName place={family.place} />
					</span>
				</span>
				<Button
					type="button"
					variant="outline"
					size="sm"
					onClick={() => leaveForm(() => choose(undefined))}
				>
					Ganti
				</Button>
			</div>
		</FormSection>
	);
}

/** Where a form goes once its change is recorded. */
export function useAfterChange() {
	const navigate = useNavigate();
	return {
		toFamily: (id: string) =>
			void navigate({
				to: "/admin/kependudukan/keluarga/$id",
				params: { id },
				// What stands in the form is saved.
				ignoreBlocker: true,
			}),
		toChange: ({ id }: ChangeDetail) =>
			void navigate({
				to: "/admin/kependudukan/peristiwa/$id",
				params: { id },
				ignoreBlocker: true,
			}),
	};
}
