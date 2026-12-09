import type { PublicDocument } from "@/api/public/model";
import { IconDownload } from "@/components/site/icons/download";
import { IconFile } from "@/components/site/icons/file";
import { fileSize } from "@/lib/site/format";
import { HomeSection } from "./section";

// The newest Transparency Documents, each a direct download.
export function LatestDocuments({
	items,
}: Readonly<{ items: PublicDocument[] }>) {
	if (!items.length) return null;
	return (
		<HomeSection
			id="dokumen-judul"
			title="Dokumen terbaru"
			more={["/dokumen", "Semua dokumen"]}
			className="home-muted"
		>
			<ul className="home-rows">
				{items.map((doc) => (
					<li key={doc.file.url} className="home-card">
						<span className="home-icon">
							<IconFile />
						</span>
						<div>
							<h3>{doc.title}</h3>
							<p>
								Tahun {doc.fiscal_year} · PDF · {fileSize(doc.file.bytes)}
							</p>
						</div>
						<a
							href={doc.file.url}
							download={doc.file.name}
							aria-label={`Unduh ${doc.title}`}
							className="site-btn site-btn-outline"
						>
							<IconDownload />
							Unduh
						</a>
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
