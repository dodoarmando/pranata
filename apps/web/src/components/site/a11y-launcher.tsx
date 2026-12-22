import {
	lazy,
	Suspense,
	useCallback,
	useEffect,
	useRef,
	useState,
} from "react";
import { IconAccess } from "@/components/site/icons/access";
import { SiteButton } from "@/components/ui/site";
import { pushEscape } from "@/lib/site/escape";

// The panel's code loads on the first click (D-08): most visitors never open
// it, and the stored settings apply without it (A11Y_PREPAINT in __root).
const A11yPanel = lazy(() =>
	import(
		/* webpackChunkName: "a11y-panel" */ "@/components/site/a11y-panel"
	).then((m) => ({ default: m.A11yPanel })),
);

// The hash that opens the panel at once, for a link such as /#aksesibilitas.
const PANEL_HASH = "#aksesibilitas";

// The tab on the right edge that opens the accessibility panel (D-09).
export function A11yLauncher() {
	const [loaded, setLoaded] = useState(false);
	const [open, setOpen] = useState(false);
	const tab = useRef<HTMLButtonElement>(null);

	useEffect(() => {
		if (window.location.hash === PANEL_HASH) {
			setLoaded(true);
			setOpen(true);
		}
	}, []);

	const close = useCallback(() => {
		setOpen(false);
		tab.current?.focus();
	}, []);

	// Registered on opening, not by the panel: its code may still be loading.
	useEffect(() => {
		if (open) return pushEscape(close);
	}, [open, close]);

	return (
		<div className="a11y" data-open={open ? "" : undefined}>
			<SiteButton
				ref={tab}
				variant="icon"
				className="a11y-tab"
				aria-label="Buka pengaturan aksesibilitas"
				aria-expanded={open}
				aria-controls={loaded ? "a11y-panel" : undefined}
				onClick={() => {
					setLoaded(true);
					setOpen(!open);
				}}
			>
				<IconAccess />
			</SiteButton>
			{loaded ? (
				<Suspense fallback={null}>
					<A11yPanel open={open} onClose={close} />
				</Suspense>
			) : null}
		</div>
	);
}
