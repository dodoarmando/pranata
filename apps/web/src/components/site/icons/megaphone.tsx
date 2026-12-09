import { type IconProps, Svg } from "./svg";

export function IconMegaphone({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M3 10v4l12 5V5zM15 9a3 3 0 0 1 0 6M7 15l1.5 5h3L10 16"
		/>
	);
}
