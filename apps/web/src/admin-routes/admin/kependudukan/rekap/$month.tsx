import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { PageError } from "@/admin/page";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { MonthPage } from "@/admin/population/month-page";
import { firstDayOf, monthName } from "@/admin/population/months";
import { PopulationScreen } from "@/admin/population/screen";
import { messageFor } from "@/lib/errors";

export const Route = createFileRoute("/admin/kependudukan/rekap/$month")({
	beforeLoad: onlyAfterLock,
	component: () => {
		const month = firstDayOf(Route.useParams().month);
		const title = month ? `Rekap ${monthName(month)}` : "Rekap bulanan";
		useDocumentTitle(title);
		return (
			<PopulationScreen title={title} permission="resident.read">
				{month ? (
					<MonthPage key={month} month={month} />
				) : (
					<PageError>{messageFor("month_not_found")}</PageError>
				)}
			</PopulationScreen>
		);
	},
});
