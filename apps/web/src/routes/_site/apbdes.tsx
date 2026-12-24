import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicApbdes } from "@/api/public/client";
import type {
	Amounts,
	LineRealisation,
	PublicApbdes,
	Totals,
} from "@/api/public/model";
import { type Chip, Chips } from "@/components/site/chips";
import { PageHero } from "@/components/site/page-hero";
import { formatRupiah } from "@/lib/rupiah";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { yearParam } from "@/lib/site/filters";
import { decimal, longDate } from "@/lib/site/format";
import { optional } from "@/lib/site/optional";
import {
	type SiteSearch,
	seoHead,
	siteSearch,
	siteSearchDeps,
} from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const LEAD =
	"Rencana pendapatan, belanja, dan pembiayaan desa setiap tahun anggaran, beserta realisasinya.";

type Line = { key: string; label: string };

const INCOME: Line[] = [
	{ key: "income.pad", label: "Pendapatan Asli Desa" },
	{ key: "income.dana_desa", label: "Dana Desa" },
	{ key: "income.tax_share", label: "Bagi hasil pajak dan retribusi" },
	{ key: "income.add", label: "Alokasi Dana Desa" },
	{ key: "income.province_aid", label: "Bantuan keuangan provinsi" },
	{ key: "income.regency_aid", label: "Bantuan keuangan kabupaten" },
	{ key: "income.other", label: "Pendapatan lain-lain" },
];
const SPENDING: Line[] = [
	{ key: "spending.governance", label: "Penyelenggaraan Pemerintahan Desa" },
	{ key: "spending.development", label: "Pelaksanaan Pembangunan Desa" },
	{ key: "spending.community", label: "Pembinaan Kemasyarakatan" },
	{ key: "spending.empowerment", label: "Pemberdayaan Masyarakat" },
	{
		key: "spending.emergency",
		label: "Penanggulangan Bencana, Darurat dan Mendesak",
	},
];
const FINANCING: Line[] = [
	{ key: "financing.receipts", label: "Penerimaan pembiayaan" },
	{ key: "financing.expenditures", label: "Pengeluaran pembiayaan" },
];

// The amount of a line key such as "income.pad".
function amountOf(amounts: Amounts, key: string): number {
	const [group, name] = key.split(".") as [keyof Amounts, string];
	return (amounts[group] as unknown as Record<string, number>)[name] ?? 0;
}

// One year's APBDes; the newest year without `tahun`. A year that is not a
// plain four-digit one is ignored; one out of range shows no data. Server
// only (D-08).
const loadApbdes = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, search: SiteSearch) => {
		const year = yearParam(search.tahun);
		const apbdes = await optional(
			getPublicApbdes(year ? { year: Number(year) } : undefined),
			[404, 422],
		);
		const seo: Seo = {
			title: apbdes ? `APBDes ${apbdes.fiscal_year}` : "APBDes",
			description: LEAD,
			path: "/apbdes",
			query: year ? { tahun: year } : {},
		};
		return { seo, apbdes, year };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/apbdes")({
	validateSearch: siteSearch,
	loaderDeps: siteSearchDeps,
	loader: (ctx) => loadApbdes(ctx, ctx.deps),
	head: seoHead,
	component: Apbdes,
});

function Rows({
	lines,
	amounts,
}: Readonly<{ lines: Line[]; amounts: Amounts }>) {
	return (
		<>
			{lines.map(({ key, label }) => (
				<tr key={key}>
					<th scope="row">{label}</th>
					<td>{formatRupiah(amountOf(amounts, key))}</td>
				</tr>
			))}
		</>
	);
}

function Sum({
	label,
	value,
	of,
}: Readonly<{
	label: string;
	value: number;
	// What the total is a part of, for its percentage.
	of?: number;
}>) {
	return (
		<tr className="site-sum">
			<th scope="row">{label}</th>
			<td>
				{formatRupiah(value)}
				{of ? <small>{decimal((value / of) * 100)}%</small> : null}
			</td>
		</tr>
	);
}

function Budget({ apbdes }: Readonly<{ apbdes: PublicApbdes }>) {
	const { amounts, totals } = apbdes;
	return (
		<div className="site-budget">
			<table className="site-table">
				<caption>Pendapatan</caption>
				<tbody>
					<Rows lines={INCOME} amounts={amounts} />
					<Sum label="Jumlah pendapatan" value={totals.income} />
				</tbody>
			</table>
			<table className="site-table">
				<caption>Belanja per bidang</caption>
				<tbody>
					<Rows lines={SPENDING} amounts={amounts} />
					<Sum label="Jumlah belanja" value={totals.spending} />
				</tbody>
			</table>
			<table className="site-table">
				<caption>Pembiayaan</caption>
				<tbody>
					<Rows lines={FINANCING} amounts={amounts} />
					<Sum label="Pembiayaan netto" value={totals.net_financing} />
				</tbody>
			</table>
			<table className="site-table">
				<caption>Ringkasan</caption>
				<tbody>
					<Sum
						label={totals.surplus < 0 ? "Defisit" : "Surplus"}
						value={totals.surplus}
					/>
					<Sum label="Sisa lebih pembiayaan (SiLPA)" value={totals.remaining} />
				</tbody>
			</table>
		</div>
	);
}

function Realisation({
	semester,
	amounts,
	totals,
	basisPoints,
	budget,
}: Readonly<{
	semester: number;
	budget: Totals;
	amounts: Amounts;
	totals: Totals;
	basisPoints: LineRealisation[];
}>) {
	const percent = (key: string) => {
		const value = basisPoints.find((line) => line.line === key)?.value;
		return value == null ? "–" : `${decimal(value / 100)}%`;
	};
	return (
		<section className="site-sec" aria-labelledby="realisasi-judul">
			<div className="site-wrap">
				<h2 id="realisasi-judul" className="site-display site-h2">
					Realisasi Semester {semester === 1 ? "I" : "II"}
				</h2>
				<p className="site-version">Dibandingkan dengan anggaran setiap pos.</p>
				<div className="site-budget">
					{[
						{
							title: "Pendapatan",
							lines: INCOME,
							total: totals.income,
							of: budget.income,
						},
						{
							title: "Belanja",
							lines: SPENDING,
							total: totals.spending,
							of: budget.spending,
						},
					].map(({ title, lines, total, of }) => (
						<table className="site-table" key={title}>
							<caption>{title}</caption>
							<tbody>
								{lines.map(({ key, label }) => (
									<tr key={key}>
										<th scope="row">{label}</th>
										<td>
											{formatRupiah(amountOf(amounts, key))}
											<small>{percent(key)}</small>
										</td>
									</tr>
								))}
								<Sum
									label={`Jumlah ${title.toLowerCase()}`}
									value={total}
									of={of}
								/>
							</tbody>
						</table>
					))}
				</div>
			</div>
		</section>
	);
}

function Apbdes() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { apbdes, year } = Route.useLoaderData();
	if (!village) return null;

	const crumbs = [
		{ label: "Beranda", to: "/" },
		{ label: "Data Desa" },
		{ label: "APBDes" },
	];
	if (!apbdes) {
		return (
			<>
				<PageHero title="APBDes" crumbs={crumbs} lead={LEAD} tab="/apbdes" />
				<section className="site-sec" aria-label="APBDes">
					<div className="site-wrap">
						<p className="site-empty">APBDes belum diterbitkan.</p>
					</div>
				</section>
			</>
		);
	}

	const chips: Chip[] = apbdes.years.map((y) => ({
		key: String(y),
		label: String(y),
		href: `/apbdes?tahun=${y}`,
	}));
	const { version, realisation } = apbdes;
	return (
		<>
			<PageHero
				title={`APBDes Tahun ${apbdes.fiscal_year}`}
				crumbs={crumbs}
				lead={LEAD}
				tab="/apbdes"
			/>
			<section className="site-sec" aria-label="Anggaran">
				<div className="site-wrap">
					{apbdes.years.length > 1 ? (
						<div className="site-tools">
							<Chips
								label="Pilih tahun"
								items={chips}
								current={year || String(apbdes.fiscal_year)}
							/>
						</div>
					) : null}
					<p className="site-version">
						Versi {version.number === 1 ? "awal" : "Perubahan"}, ditetapkan{" "}
						{longDate(version.adopted_on, village.time_zone)}.{" "}
						{realisation ? (
							<a href="#realisasi-judul" className="site-more">
								Lihat realisasinya
							</a>
						) : null}
					</p>
					<Budget apbdes={apbdes} />
				</div>
			</section>
			{realisation ? (
				<Realisation
					semester={realisation.semester}
					amounts={realisation.amounts}
					totals={realisation.totals}
					basisPoints={realisation.basis_points}
					budget={apbdes.totals}
				/>
			) : null}
		</>
	);
}
