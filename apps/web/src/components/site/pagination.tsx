import { IconArrow } from "@/components/site/icons/arrow";
import { IconLeft } from "@/components/site/icons/left";
import { pageHref, pageLinks } from "@/lib/site/pagination";

type PaginationProps = {
	current: number;
	total: number;
	perPage: number;
	// The nav landmark's name, for example "Halaman berita".
	label: string;
	// The list's address and the parameters its loader kept (`seo.path` and
	// `seo.query`), never the location's: a cached page must not link with
	// the words of whoever rendered it.
	path: string;
	query: Record<string, string> | undefined;
};

// Numbered page links, plain anchors that keep the page's other parameters
// (`kategori`, ...) and set `halaman` (absent for page 1).
export function Pagination({
	current,
	total,
	perPage,
	label,
	path,
	query = {},
}: PaginationProps) {
	const pages = Math.ceil(total / perPage);
	if (pages < 2) return null;
	const href = (page: number) => pageHref(path, query, page);

	return (
		<nav className="site-pager" aria-label={label}>
			<ul>
				{current > 1 ? (
					<li>
						<a
							href={href(Math.min(current - 1, pages))}
							aria-label="Halaman sebelumnya"
						>
							<IconLeft />
						</a>
					</li>
				) : null}
				{pageLinks(current, total, perPage).map((page, index) => (
					// A gap is told apart by its place among the links.
					<li key={page === "gap" ? `gap-${index}` : page}>
						{page === "gap" ? (
							<span aria-hidden="true">…</span>
						) : (
							<a
								href={href(page)}
								aria-label={`Halaman ${page}`}
								aria-current={page === current ? "page" : undefined}
							>
								{page}
							</a>
						)}
					</li>
				))}
				{current < pages ? (
					<li>
						<a href={href(current + 1)} aria-label="Halaman berikutnya">
							<IconArrow />
						</a>
					</li>
				) : null}
			</ul>
		</nav>
	);
}
