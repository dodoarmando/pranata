import {
	createFileRoute,
	notFound,
	useLoaderData,
} from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { ApiError } from "@/api/fetcher";
import { getPublicPopulation } from "@/api/public/client";
import type { PublicGroup, PublicHamletFigure } from "@/api/public/model";
import { FigureBars, FigureTotals } from "@/components/site/figures";
import { NotFound } from "@/components/site/not-found";
import { PageHero } from "@/components/site/page-hero";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { AGE_BANDS, asOfNote, shownCount } from "@/lib/site/figures";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";
import { ifPrepared } from "@/lib/site/unprepared";

const LEAD = "Jumlah warga dan keluarga di desa, tanpa nama atau data pribadi.";
const SEO: Seo = {
	title: "Data Penduduk",
	description: LEAD,
	path: "/penduduk",
};

// The figures, or a 404 while there are none to show (D-89). An unprepared
// site is the layout's 503, not a 404. Any other error is thrown, so the HTML
// cache can serve a stale copy. Server only (D-08).
const loadFigures = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => {
		try {
			return { seo: SEO, figures: await ifPrepared(getPublicPopulation) };
		} catch (error) {
			if (error instanceof ApiError && error.status === 404) throw notFound();
			throw error;
		}
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/penduduk")({
	// The loader, the page and its 404 share one chunk: no separate preload.
	codeSplitGroupings: [["loader", "component", "notFoundComponent"]],
	loader: (ctx) => loadFigures(ctx),
	head: seoHead,
	component: Population,
	notFoundComponent: NotFound,
});

// The Hamlets, under the Village's own word for them.
function Hamlets({
	term,
	hamlets,
}: Readonly<{ term: string; hamlets: PublicHamletFigure[] }>) {
	if (!hamlets.length) return null;
	return (
		<section aria-labelledby="dusun-judul">
			<h2 id="dusun-judul" className="site-display site-h2">
				Menurut {term.toLowerCase()}
			</h2>
			<table
				className="site-table site-figure-table"
				aria-labelledby="dusun-judul"
			>
				<thead>
					<tr>
						<th scope="col">{term}</th>
						<th scope="col">Penduduk</th>
						<th scope="col">Keluarga</th>
					</tr>
				</thead>
				<tbody>
					{hamlets.map((hamlet) => (
						<tr key={hamlet.name}>
							<th scope="row">{hamlet.name}</th>
							<td>{shownCount(hamlet.people)}</td>
							<td>{shownCount(hamlet.families)}</td>
						</tr>
					))}
				</tbody>
			</table>
		</section>
	);
}

// Education or occupation: not everyone has one recorded.
function Groups({
	kind,
	groups,
}: Readonly<{ kind: string; groups: PublicGroup[] }>) {
	if (!groups.length) return null;
	const id = `${kind}-judul`;
	return (
		<section aria-labelledby={id}>
			<h2 id={id} className="site-display site-h2">
				Menurut {kind}
			</h2>
			<p className="site-version">
				Jumlahnya bisa lebih kecil dari jumlah penduduk, karena {kind} sebagian
				warga belum tercatat.
			</p>
			<FigureBars rows={groups} />
		</section>
	);
}

function Population() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { figures } = Route.useLoaderData();
	if (!village || !figures) return null;

	return (
		<>
			<PageHero
				title="Data Penduduk"
				crumbs={[
					{ label: "Beranda", to: "/" },
					{ label: "Data Desa" },
					{ label: "Data Penduduk" },
				]}
				lead={LEAD}
				tab="/penduduk"
			/>
			<div className="site-wrap site-sec site-figures">
				<section aria-labelledby="jumlah-judul">
					<h2 id="jumlah-judul" className="site-display site-h2">
						Jumlah penduduk
					</h2>
					<p className="site-version">{asOfNote(figures)}</p>
					<FigureTotals figures={figures} />
				</section>
				<Hamlets
					term={village.settings.hamlet_term}
					hamlets={figures.hamlets}
				/>
				<section aria-labelledby="umur-judul">
					<h2 id="umur-judul" className="site-display site-h2">
						Menurut umur
					</h2>
					<FigureBars
						rows={figures.ages.map((people, band) => ({
							label: AGE_BANDS[band] ?? "",
							people,
						}))}
					/>
				</section>
				<Groups kind="pendidikan" groups={figures.education} />
				<Groups kind="pekerjaan" groups={figures.occupation} />
				<section aria-labelledby="cara-judul">
					<h2 id="cara-judul" className="site-display site-h2">
						Cara membaca angka
					</h2>
					<p className="site-version">
						Angka diperbarui setelah laporan bulanan dikirim ke kecamatan. Angka
						1 sampai 4 ditulis “kurang dari 5”, dan angka lain dapat ikut
						disamarkan, supaya warga tidak mudah dikenali. “Tidak ditampilkan”
						berarti jumlah dalam rincian itu terlalu sedikit untuk disamarkan
						dengan cara lain, dan kelompok pendidikan atau pekerjaan yang kecil
						digabung ke “Lainnya”.
					</p>
				</section>
			</div>
		</>
	);
}
