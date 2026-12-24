import { useCurrentInView } from "@/lib/site/scroll-to-current";

export type Chip = { key: string; label: string; href: string };

type ChipsProps = {
	// The nav landmark's name, for example "Saring kategori".
	label: string;
	items: Chip[];
	// The `key` of the chip that is on now.
	current: string;
};

// Filter links (plain anchors with query parameters, D-11); the one that is
// on carries aria-current. On a phone they are one row that scrolls.
export function Chips({ label, items, current }: ChipsProps) {
	const row = useCurrentInView<HTMLUListElement>();
	return (
		<nav className="site-chips" aria-label={label}>
			<ul ref={row}>
				{items.map((chip) => (
					<li key={chip.key}>
						<a
							href={chip.href}
							aria-current={chip.key === current ? "true" : undefined}
						>
							{chip.label}
						</a>
					</li>
				))}
			</ul>
		</nav>
	);
}
