import type { PublicDocument } from "@/api/public/model";
import { DocumentRow } from "@/components/site/document-row";
import { keyed } from "@/lib/site/keys";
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
		>
			<ul className="site-list">
				{keyed(items, (doc) => doc.file.url).map(({ key, item }) => (
					<DocumentRow key={key} doc={item} level={3} />
				))}
			</ul>
		</HomeSection>
	);
}
