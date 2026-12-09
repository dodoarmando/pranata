export type Chip = { key: string; label: string; href: string };

type ChipsProps = {
	// The nav landmark's name, for example "Saring kategori".
	label: string;
	items: Chip[];
	// The `key` of the chip that is on now.
	current: string;
};

// Filter links (plain anchors with query parameters, D-11); the one that is
// on carries aria-current.
export function Chips({ label, items, current }: ChipsProps) {
	return (
		<nav className="site-chips" aria-label={label}>
			<ul>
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
