import type { MenuEntry } from "@/lib/site/menu";

type SideNavProps = {
	group: MenuEntry;
	// The address of this page; its link is marked as the current one.
	current: string;
};

// The side navigation of a menu group: its title and its links, as in the
// header menu (the Pages under it come with `buildMenu`).
export function SideNav({ group, current }: Readonly<SideNavProps>) {
	return (
		<nav
			className="home-card site-side-nav"
			aria-label={`Halaman ${group.label.toLowerCase()}`}
		>
			<h2>{group.label}</h2>
			<ul>
				{group.children?.map((link) => (
					<li key={link.to}>
						<a
							href={link.to}
							aria-current={link.to === current ? "page" : undefined}
						>
							{link.label}
						</a>
					</li>
				))}
			</ul>
		</nav>
	);
}
