import { type IconProps, Svg } from "./svg";

export function IconAccess({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M12 6a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM4 8.5l8 1.5 8-1.5M12 10v4.5M12 14.5L8.5 22M12 14.5l3.5 7.5"
		/>
	);
}
