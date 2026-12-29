import { useLoaderData } from "@tanstack/react-router";
import { useMemo } from "react";
import { buildMenu, groupOf } from "@/lib/site/menu";
import { useCurrentInView } from "@/lib/site/scroll-to-current";

// The pages of the menu group that lists `current`, so a visitor goes from
// one to the next without opening the menu. Nothing for a page on its own.
export function SiblingTabs({ current }: Readonly<{ current: string }>) {
	const menuPages = useLoaderData({
		from: "/_site",
		select: (data) => data.menuPages,
	});
	const hasFigures = useLoaderData({
		from: "/_site",
		select: (data) => data.hasFigures,
	});
	const group = useMemo(
		() => groupOf(buildMenu(menuPages, hasFigures), current),
		[menuPages, hasFigures, current],
	);
	const row = useCurrentInView<HTMLUListElement>();
	if (!group) return null;
	return (
		<nav
			className="site-tabs"
			aria-label={`Halaman ${group.label.toLowerCase()}`}
		>
			<ul ref={row}>
				{group.children.map((link) => (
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
