import { SiblingTabs } from "@/components/site/sibling-tabs";

export type Crumb = { label: string; to?: string };

type PageHeroProps = {
	title: string;
	// From Beranda to the page; the last crumb, without `to`, is this page.
	crumbs: Crumb[];
	lead?: string;
	// The page's address in the main menu: shows the other pages of its group.
	tab?: string;
};

// The head of an inner page: breadcrumb, title, an optional lead, and the
// pages beside it in the menu.
export function PageHero({ title, crumbs, lead, tab }: PageHeroProps) {
	return (
		<header className="site-head">
			<div className="site-wrap">
				<nav aria-label="Breadcrumb">
					<ol className="site-crumbs">
						{crumbs.map((crumb, index) => (
							// Labels may repeat (a page named like its section); a crumb is
							// its address, or its place when it has none.
							<li key={crumb.to ?? `at-${index}`}>
								{crumb.to ? (
									<a href={crumb.to}>{crumb.label}</a>
								) : (
									<span
										aria-current={
											index === crumbs.length - 1 ? "page" : undefined
										}
									>
										{crumb.label}
									</span>
								)}
							</li>
						))}
					</ol>
				</nav>
				<h1 className="site-display">{title}</h1>
				{lead ? <p className="site-lead">{lead}</p> : null}
				{tab ? <SiblingTabs current={tab} /> : null}
			</div>
		</header>
	);
}
