// Line icons for the public site, drawn on a 24-unit grid. Inline SVG keeps
// them out of any icon library (D-08). Add icons as pages need them.

type IconProps = { className?: string };

function Svg({ d, className }: IconProps & { d: string }) {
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

export function IconSearch({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM21 21l-5-5"
		/>
	);
}

export function IconMenu({ className }: IconProps) {
	return <Svg className={className} d="M3 6h18M3 12h18M3 18h18" />;
}

export function IconClose({ className }: IconProps) {
	return <Svg className={className} d="M6 6l12 12M18 6L6 18" />;
}

export function IconArrow({ className }: IconProps) {
	return <Svg className={className} d="M5 12h14M13 6l6 6-6 6" />;
}

export function IconExternal({ className }: IconProps) {
	return <Svg className={className} d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6" />;
}

export function IconDownload({ className }: IconProps) {
	return <Svg className={className} d="M12 3v12M7 10l5 5 5-5M4 21h16" />;
}

export function IconPin({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M12 22s7-6.5 7-12a7 7 0 0 0-14 0c0 5.5 7 12 7 12zM12 12.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z"
		/>
	);
}

export function IconPhone({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M5 3h4l2 5-2.5 1.5a11 11 0 0 0 6 6L16 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 5a2 2 0 0 1 2-2z"
		/>
	);
}

export function IconMail({ className }: IconProps) {
	return <Svg className={className} d="M3 5h18v14H3zM3 6l9 7 9-7" />;
}

export function IconClock({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 6v6l4 2"
		/>
	);
}

export function IconCalendar({ className }: IconProps) {
	return <Svg className={className} d="M4 5h16v16H4zM4 10h16M8 3v4M16 3v4" />;
}

export function IconChevron({ className }: IconProps) {
	return <Svg className={className} d="M6 9l6 6 6-6" />;
}

export function IconAccess({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M12 6a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM4 8.5l8 1.5 8-1.5M12 10v4.5M12 14.5L8.5 22M12 14.5l3.5 7.5"
		/>
	);
}

export function IconImage({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M3 4h18v16H3zM3 16l5-5 4 4 3-3 6 6M15.5 9.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3z"
		/>
	);
}

export function IconShare({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M18 8a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 22a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.6 13.5l6.8 4M15.4 6.5l-6.8 4"
		/>
	);
}

export function IconLink({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7"
		/>
	);
}

export function IconLeft({ className }: IconProps) {
	return <Svg className={className} d="M19 12H5M11 6l-6 6 6 6" />;
}

export function IconAlert({ className }: IconProps) {
	return <Svg className={className} d="M12 3l10 18H2zM12 10v4M12 18h.01" />;
}

export function IconBuilding({ className }: IconProps) {
	return (
		<Svg className={className} d="M3 21h18M5 21V8l7-5 7 5v13M9 21v-6h6v6" />
	);
}

export function IconUsers({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM2 21v-1a6 6 0 0 1 12 0v1M16 3.5a4 4 0 0 1 0 7.5M22 21v-1a6 6 0 0 0-4-5.6"
		/>
	);
}

export function IconNews({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M4 4h13v16H6a2 2 0 0 1-2-2zM17 8h3v10a2 2 0 0 1-2 2M8 8h5M8 12h5M8 16h3"
		/>
	);
}

export function IconFile({ className }: IconProps) {
	return (
		<Svg className={className} d="M6 2h9l5 5v15H6zM14 2v6h6M9 13h8M9 17h8" />
	);
}

export function IconChart({ className }: IconProps) {
	return <Svg className={className} d="M4 20V10M10 20V4M16 20v-7M21 20H3" />;
}

export function IconMegaphone({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M3 10v4l12 5V5zM15 9a3 3 0 0 1 0 6M7 15l1.5 5h3L10 16"
		/>
	);
}
