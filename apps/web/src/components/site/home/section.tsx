import type { ReactNode } from "react";
import { IconArrow } from "@/components/site/icons/arrow";

type HomeSectionProps = {
	// The heading's id, which labels the section.
	id: string;
	// The section's own id, as the target of a link such as /profil#visi-misi.
	anchor?: string;
	title: string;
	// The "Semua …" link to the full list: [href, label].
	more?: [string, string];
	// For screen readers only.
	hiddenTitle?: boolean;
	className?: string;
	children: ReactNode;
};

// One home page section (D-58): a landmark named by its h2, with an optional
// link to the page that lists everything.
export function HomeSection({
	id,
	anchor,
	title,
	more,
	hiddenTitle,
	className,
	children,
}: HomeSectionProps) {
	return (
		<section
			id={anchor}
			className={className ? `home-sec ${className}` : "home-sec"}
			aria-labelledby={id}
		>
			<div className="site-wrap">
				{hiddenTitle ? (
					<h2 id={id} className="sr-only">
						{title}
					</h2>
				) : (
					<div className="home-head">
						<h2 id={id}>{title}</h2>
						{more ? (
							<a href={more[0]} className="home-more">
								{more[1]}
								<IconArrow />
							</a>
						) : null}
					</div>
				)}
				{children}
			</div>
		</section>
	);
}
