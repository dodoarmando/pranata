import type { PublicDocument } from "@/api/public/model";
import { IconDownload } from "@/components/site/icons/download";
import { DOCUMENT_TYPE_LABELS } from "@/lib/document-types";
import { fileSize } from "@/lib/site/format";

type DocumentRowProps = {
	doc: PublicDocument;
	// The heading level under the page's own outline.
	level: 2 | 3;
};

// One Transparency Document with its download: the home page's and the
// documents page's.
export function DocumentRow({ doc, level }: DocumentRowProps) {
	const Heading = level === 2 ? "h2" : "h3";
	return (
		<li className="site-row">
			<div>
				<Heading>{doc.title}</Heading>
				<p>
					{DOCUMENT_TYPE_LABELS[doc.document_type]}, tahun {doc.fiscal_year}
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
				<small>PDF {fileSize(doc.file.bytes)}</small>
			</a>
		</li>
	);
}
