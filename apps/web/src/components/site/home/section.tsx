import type { ReactNode } from "react";

type HomeSectionProps = {
	// The heading's id, which labels the section.
	id: string;
	// The section's own id, as the target of a link such as /profil#visi-misi.
	anchor?: string;
	title: string;
	// Under the title: which version, which period.
	note?: string | null;
	// The "Semua …" link to the full list: [href, label].
	more?: [string, string];
	// For screen readers only.
	hiddenTitle?: boolean;
	// Pictures take the page's whole width under their heading. Anything that
	// reads as a list keeps its heading in a column of its own on the left.
	wide?: boolean;
	className?: string;
	children: ReactNode;
};

// One section of a page (D-58): a landmark named by its h2, with an optional
// link to the page that lists everything.
export function HomeSection({
	id,
	anchor,
	title,
	note,
	more,
	hiddenTitle,
	wide,
	className,
	children,
}: HomeSectionProps) {
	return (
		<section
			id={anchor}
			className={["home-sec", wide || hiddenTitle ? "is-wide" : null, className]
				.filter(Boolean)
				.join(" ")}
			aria-labelledby={id}
		>
			<div className="site-wrap">
				{hiddenTitle ? (
					<h2 id={id} className="sr-only">
						{title}
					</h2>
				) : (
					<div className="home-head">
						<h2 id={id} className="site-display">
							{title}
						</h2>
						{note ? <p>{note}</p> : null}
						{more ? (
							<a href={more[0]} className="site-more">
								{more[1]}
							</a>
						) : null}
					</div>
				)}
				<div className="home-body">{children}</div>
			</div>
		</section>
	);
}
