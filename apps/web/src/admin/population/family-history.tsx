import { useQuery } from "@tanstack/react-query";
import { errorMessage } from "@/admin/government/error-message";
import { Empty } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import { ChangeTable } from "@/admin/population/event-list";
import {
	getListChangesUrl,
	listChanges,
} from "@/api/generated/population/population";

/** What was recorded of a Family since the lock, the latest date first. */
export function FamilyHistory({ id }: Readonly<{ id: string }>) {
	const search = { filter: { family_id: id } };
	const { data, error } = useQuery({
		queryKey: [getListChangesUrl(), search],
		queryFn: ({ signal }) => listChanges(search, { signal }),
	});
	return (
		<section aria-label="Catatan perubahan" className="grid gap-3">
			<h2 className="text-base font-semibold">Catatan perubahan</h2>
			{data ? (
				data.total > 0 ? (
					<ChangeTable rows={data.changes} />
				) : (
					<Empty>Belum ada peristiwa atau perpindahan yang dicatat.</Empty>
				)
			) : error ? (
				<PageError>{errorMessage(error)}</PageError>
			) : (
				<PageLoading />
			)}
			{data && data.total > data.changes.length ? (
				<p className="text-sm/relaxed text-muted-foreground">
					{data.changes.length} catatan terakhir ditampilkan.
				</p>
			) : null}
		</section>
	);
}
