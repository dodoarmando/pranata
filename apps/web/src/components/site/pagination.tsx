import { useLocation } from "@tanstack/react-router";
import { IconArrow } from "@/components/site/icons/arrow";
import { IconLeft } from "@/components/site/icons/left";
import { pageLinks } from "@/lib/site/pagination";
import { siteSearch } from "@/lib/site/route-options";

type PaginationProps = {
	current: number;
	total: number;
	perPage: number;
	// The nav landmark's name, for example "Halaman berita".
	label: string;
};

// Numbered page links, plain anchors that keep the page's other parameters
// (`kategori`, ...) and set `halaman` (absent for page 1).
export function Pagination({
	current,
	total,
	perPage,
	label,
}: PaginationProps) {
	const { pathname, search } = useLocation();
	const pages = Math.ceil(total / perPage);
	if (pages < 2) return null;

	const kept = Object.entries(siteSearch(search)).filter(
		([key, value]) => key !== "halaman" && value,
	);
	const href = (page: number) => {
		const params = new URLSearchParams(kept as [string, string][]);
		if (page > 1) params.set("halaman", String(page));
		const query = params.toString();
		return query ? `${pathname}?${query}` : pathname;
	};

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
