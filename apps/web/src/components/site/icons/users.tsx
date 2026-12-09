import { type IconProps, Svg } from "./svg";

export function IconUsers({ className }: IconProps) {
	return (
		<Svg
			className={className}
			d="M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM2 21v-1a6 6 0 0 1 12 0v1M16 3.5a4 4 0 0 1 0 7.5M22 21v-1a6 6 0 0 0-4-5.6"
		/>
	);
}
