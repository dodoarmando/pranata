import { type IconProps, Svg } from "./svg";

export function IconImage({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M3 4h18v16H3zM3 16l5-5 4 4 3-3 6 6M15.5 9.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3z"
		/>
	);
}
