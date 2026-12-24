import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicContacts, getPublicVillageMap } from "@/api/public/client";
import type { VillageProfile } from "@/api/public/model";
import { ContactRow } from "@/components/site/contact-row";
import { IconExternal } from "@/components/site/icons/external";
import { IconMail } from "@/components/site/icons/mail";
import { IconPhone } from "@/components/site/icons/phone";
import { IconPin } from "@/components/site/icons/pin";
import { IconWhatsapp } from "@/components/site/icons/whatsapp";
import { OfficeStatusLine } from "@/components/site/office-status";
import { PageHero } from "@/components/site/page-hero";
import { groupOfficeHours } from "@/lib/office-hours";
import { regencyLabel } from "@/lib/region-labels";
import { telHref, whatsappHref } from "@/lib/site/contact";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { keyed } from "@/lib/site/keys";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";
import { zoneAbbreviation } from "@/lib/zone";

const LEAD =
	"Nomor telepon yang mungkin warga butuhkan, dari keadaan darurat hingga layanan umum.";
const SEO: Seo = {
	title: "Kontak penting",
	description: LEAD,
	path: "/kontak",
};

// The Contact groups and the map's directions link. Server only (D-08).
const loadContacts = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => {
		const [groups, map] = await Promise.all([
			optional(getPublicContacts()),
			optional(getPublicVillageMap({ boundary: "false" })),
		]);
		return {
			seo: SEO,
			groups: groups ?? [],
			directionsUrl: map?.directions_url ?? null,
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/kontak")({
	loader: (ctx) => loadContacts(ctx),
	head: seoHead,
	component: Contacts,
});

function OfficeCard({
	village,
	directionsUrl,
}: Readonly<{ village: VillageProfile; directionsUrl: string | null }>) {
	const { office, office_hours } = village.settings;
	const zone = zoneAbbreviation(village.time_zone);
	const place = [
		office.address,
		`Kec. ${village.district}`,
		regencyLabel(village.regency),
		`${village.province}${office.postal_code ? ` ${office.postal_code}` : ""}`,
	]
		.filter(Boolean)
		.join(", ");
	const hours = office_hours.length ? groupOfficeHours(office_hours) : [];
	return (
		<section className="site-office" aria-labelledby="kantor-judul">
			<h2 id="kantor-judul" className="site-display">
				Kantor Desa {village.name}
			</h2>
			{hours.length ? <OfficeStatusLine village={village} /> : null}
			<ul className="site-contact">
				<li>
					<IconPin />
					<address>{place}</address>
				</li>
				{office.phone ? (
					<li>
						<IconPhone />
						<a href={telHref(office.phone)}>{office.phone}</a>
					</li>
				) : null}
				{office.whatsapp ? (
					<li>
						<IconWhatsapp />
						<a
							href={whatsappHref(office.whatsapp)}
							target="_blank"
							rel="noopener"
						>
							{office.whatsapp} (WhatsApp)
						</a>
					</li>
				) : null}
				{office.email ? (
					<li>
						<IconMail />
						<a href={`mailto:${office.email}`}>{office.email}</a>
					</li>
				) : null}
			</ul>
			{hours.length ? (
				<dl className="site-hours">
					{hours.map((run) => (
						<div key={run.days}>
							<dt>{run.days}</dt>
							<dd>
								{run.hours === "Tutup" ? run.hours : `${run.hours} ${zone}`}
							</dd>
						</div>
					))}
				</dl>
			) : null}
			{directionsUrl ? (
				<a
					href={directionsUrl}
					target="_blank"
					rel="noopener"
					className="site-btn site-btn-outline"
				>
					Buka di peta
					<IconExternal />
				</a>
			) : null}
		</section>
	);
}

function Contacts() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { groups, directionsUrl } = Route.useLoaderData();
	if (!village) return null;

	return (
		<>
			<PageHero
				title="Kontak penting"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Kontak" }]}
				lead={LEAD}
			/>
			<section className="site-sec" aria-label="Kontak">
				<div className="site-wrap site-contacts">
					{/* First: on a phone the office is what most visitors look for. */}
					<aside aria-label="Kantor desa">
						<OfficeCard village={village} directionsUrl={directionsUrl} />
					</aside>
					<div className="site-groups">
						{groups.length ? (
							groups.map(({ category, contacts }) => (
								<section key={category.id} aria-labelledby={`g-${category.id}`}>
									<h2 id={`g-${category.id}`} className="site-display site-h2">
										{category.name}
									</h2>
									<ul className="site-list">
										{keyed(
											contacts,
											(contact) => `${contact.name}${contact.tel}`,
										).map(({ key, item }) => (
											<ContactRow
												key={key}
												contact={item}
												note={item.description}
											/>
										))}
									</ul>
								</section>
							))
						) : (
							<p className="site-empty">Belum ada kontak penting.</p>
						)}
					</div>
				</div>
			</section>
		</>
	);
}
