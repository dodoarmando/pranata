import { type IconProps, Svg } from "./svg";

export function IconNews({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M4 4h13v16H6a2 2 0 0 1-2-2zM17 8h3v10a2 2 0 0 1-2 2M8 8h5M8 12h5M8 16h3"
		/>
	);
}
