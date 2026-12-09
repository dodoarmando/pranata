import { type IconProps, Svg } from "./svg";

export function IconClose({ className }: IconProps) {
	return <Svg className={className} d="M6 6l12 12M18 6L6 18" />;
}
