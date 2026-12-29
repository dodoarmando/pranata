import { Link, useRouteContext } from "@tanstack/react-router";
import { PencilIcon } from "lucide-react";
import { useState } from "react";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { errorMessage } from "@/admin/government/error-message";
import { RefreshFailed } from "@/admin/government/shared";
import { PageError, PageLoading } from "@/admin/page";
import {
	bornText,
	Fact,
	Facts,
	useToday,
	wordsOf,
} from "@/admin/population/facts";
import { WithLists } from "@/admin/population/lists";
import { NumberText, useReveal } from "@/admin/population/reveal";
import { EndStayDialog, VoidStayDialog } from "@/admin/population/stay-dialogs";
import { StayMark } from "@/admin/population/stay-list";
import type { PopulationLists, StayDetail } from "@/api/generated/model";
import { revealStay, useGetStay } from "@/api/generated/population/population";
import { Button, ButtonLink } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { can } from "@/lib/permissions";
import { formatTypedDate } from "@/lib/typed-date";
import { toZonedInput } from "@/lib/village-time";

const TIMEOUT_MS = 30_000;

/** Their name, as the heading of the page alone (D-70). */
export function StayTitle({ id }: Readonly<{ id: string }>) {
	const { data } = useGetStay(id);
	if (!data) return "Penduduk sementara";
	return (
		<span className="flex flex-wrap items-center gap-x-3 gap-y-1">
			{data.name}
			<StayMark stay={data} />
		</span>
	);
}

/** What can be done with a stay that stands, for whoever may. */
export function StayActions({ id }: Readonly<{ id: string }>) {
	const { session } = useRouteContext({ from: "/admin" });
	const { data } = useGetStay(id);
	const [asking, setAsking] = useState<"end" | "void" | null>(null);
	if (!data || !can(session, "resident.write")) return null;
	const stop = () => setAsking(null);
	return (
		<>
			{data.voided ? null : (
				<>
					<Button
						type="button"
						variant="outline"
						onClick={() => setAsking("void")}
					>
						Batalkan catatan
					</Button>
					<ButtonLink
						variant="outline"
						render={
							<Link
								to="/admin/kependudukan/sementara/$id/ubah"
								params={{ id }}
							/>
						}
					>
						<PencilIcon data-icon="inline-start" />
						Ubah
					</ButtonLink>
					{data.left_on ? null : (
						<Button type="button" onClick={() => setAsking("end")}>
							Catat kepergian
						</Button>
					)}
				</>
			)}
			{/* Also when somebody else did it by now: they say so. */}
			<EndStayDialog open={asking === "end"} stay={data} onClose={stop} />
			<VoidStayDialog open={asking === "void"} stay={data} onClose={stop} />
		</>
	);
}

/** Everything that is recorded of one stay. */
export function StayPage({ id }: Readonly<{ id: string }>) {
	const stay = useGetStay(id);
	if (!stay.data) {
		return stay.isError ? (
			<PageError>{errorMessage(stay.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	return (
		<>
			{stay.isRefetchError ? (
				<RefreshFailed onRetry={() => void stay.refetch()} />
			) : null}
			<WithLists>
				{(lists) => <Stay stay={stay.data} lists={lists} />}
			</WithLists>
		</>
	);
}

function Stay({
	stay,
	lists,
}: Readonly<{ stay: StayDetail; lists: PopulationLists }>) {
	const zone = useTimeZone();
	const today = useToday();
	const { numbers, button } = useReveal({
		version: stay.updated_at,
		ask: () => revealStay(stay.id, { signal: AbortSignal.timeout(TIMEOUT_MS) }),
		hasNumbers: Boolean(stay.identity_number_masked),
	});
	return (
		<>
			<Card className="gap-4 p-4 md:p-5">
				<Facts className="lg:grid-cols-3">
					<Fact label="Datang tanggal">{formatTypedDate(stay.arrived_on)}</Fact>
					<Fact label="Pergi tanggal">
						{stay.left_on
							? formatTypedDate(stay.left_on)
							: stay.voided
								? null
								: "Masih di sini"}
					</Fact>
					<Fact label="Tinggal di rumah">{stay.host_name}</Fact>
					<Fact label="Alamat rumah itu">{stay.host_address}</Fact>
					<Fact label="Datang dari">{stay.from}</Fact>
					<Fact label="Maksud kedatangan">{stay.purpose}</Fact>
					{stay.notes ? <Fact label="Catatan">{stay.notes}</Fact> : null}
					{stay.voided ? (
						<>
							<Fact label="Dibatalkan pada">
								{formatTypedDate(toZonedInput(stay.voided.at, zone).date)}
							</Fact>
							<Fact label="Alasan pembatalan">{stay.voided.reason}</Fact>
						</>
					) : null}
				</Facts>
			</Card>
			<section aria-label="Identitas" className="grid gap-3">
				<h2 className="text-base font-semibold">Identitas</h2>
				<Card className="gap-4 p-4 md:p-5">
					<Facts className="lg:grid-cols-3">
						<Fact label="Nomor identitas">
							{stay.identity_number_masked ? (
								<NumberText
									full={numbers?.identity_number}
									masked={stay.identity_number_masked}
								/>
							) : null}
						</Fact>
						<Fact label="Jenis kelamin">{wordsOf(lists.sex, stay.sex)}</Fact>
						<Fact label="Tempat lahir">{stay.birth_place}</Fact>
						{stay.birth_date ? (
							<Fact label="Tanggal lahir">
								{bornText(stay.birth_date, today)}
							</Fact>
						) : (
							<Fact label="Umur saat datang">
								{typeof stay.age === "number" ? `${stay.age} tahun` : null}
							</Fact>
						)}
						<Fact label="Pekerjaan">{stay.occupation}</Fact>
						<Fact label="Kewarganegaraan">
							{stay.country_of_origin
								? `WNA, ${stay.country_of_origin}`
								: wordsOf(lists.citizenship, stay.nationality)}
						</Fact>
					</Facts>
					{button}
				</Card>
			</section>
		</>
	);
}
