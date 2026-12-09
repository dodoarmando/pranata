// Line icons for the public site, drawn on a 24-unit grid. Inline SVG keeps
// them out of any icon library (D-08). Each icon is its own module beside
// this one, so a page's chunks carry only the icons it renders; add icons as
// pages need them.

export type IconProps = { className?: string };

export function Svg({ d, className }: IconProps & { d: string }) {
	return (
		<svg
			viewBox="0 0 24 24"
			aria-hidden="true"
			fill="none"
			stroke="currentColor"
			strokeWidth={1.75}
			strokeLinecap="round"
			strokeLinejoin="round"
			className={className}
		>
			<path d={d} />
		</svg>
	);
}
