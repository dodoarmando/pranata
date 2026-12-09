export type Crumb = { label: string; to?: string };

type PageHeroProps = {
	title: string;
	// From Beranda to the page; the last crumb, without `to`, is this page.
	crumbs: Crumb[];
	lead?: string;
};

// The head of an inner page: breadcrumb, title and an optional lead.
export function PageHero({ title, crumbs, lead }: PageHeroProps) {
	return (
		<header className="pt-10 pb-6 md:pt-14 md:pb-8">
			<div className="mx-auto grid w-[min(100%-2rem,75rem)] justify-items-start gap-3 md:w-[min(100%-4rem,75rem)]">
				<nav aria-label="Breadcrumb">
					<ol className="flex flex-wrap gap-1.5 text-[0.8125rem] text-muted-foreground">
						{crumbs.map((crumb, index) => (
							<li
								// Labels may repeat (a page named like its section); a crumb
								// is its address, or its place when it has none.
								key={crumb.to ?? `at-${index}`}
								className="flex gap-1.5 before:text-muted-foreground first:before:hidden before:content-['/']"
							>
								{crumb.to ? (
									<a
										href={crumb.to}
										className="hover:text-primary hover:underline"
									>
										{crumb.label}
									</a>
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
				<h1 className="max-w-[50rem] text-[2rem] leading-[1.15] font-semibold tracking-[-0.02em] md:text-[2.5rem] lg:text-5xl">
					{title}
				</h1>
				{lead ? (
					<p className="max-w-[45rem] text-base text-muted-foreground md:text-lg">
						{lead}
					</p>
				) : null}
			</div>
		</header>
	);
}
