import { useLocation } from "@tanstack/react-router";
import {
	type MouseEvent,
	type SyntheticEvent,
	useCallback,
	useEffect,
	useRef,
	useState,
} from "react";
import { IconChevron } from "@/components/site/icons/chevron";
import { IconClose } from "@/components/site/icons/close";
import { IconExternal } from "@/components/site/icons/external";
import { IconMenu } from "@/components/site/icons/menu";
import { IconSearch } from "@/components/site/icons/search";
import { SiteButton } from "@/components/ui/site";
import { pushEscape } from "@/lib/site/escape";
import { keyed } from "@/lib/site/keys";
import type { MenuEntry } from "@/lib/site/menu";

// The width from which the menu is a bar instead of a drawer (styles/site/chrome.css).
const DESKTOP = "(min-width: 64rem)";

type SiteMenuProps = {
	menu: MenuEntry[];
	// The office hours line, shown at the foot of the drawer.
	hours: string | null;
	// The village services site (D-04): no button without one.
	serviceUrl: string | null;
};

// The main menu: a drawer behind a button on small screens, a bar with
// dropdowns from 64 rem. Groups are <details>, so they open without
// JavaScript; the script keeps one open at a time and closes them on an
// outside click, Escape, or when keyboard focus leaves them.
export function SiteMenu({ menu, hours, serviceUrl }: SiteMenuProps) {
	const pathname = useLocation({ select: (location) => location.pathname });
	const [open, setOpen] = useState(false);
	const [groupOpen, setGroupOpen] = useState(false);
	const [desktop, setDesktop] = useState(false);
	// Where the drawer starts: the bottom of the header.
	const [top, setTop] = useState(0);
	const nav = useRef<HTMLElement>(null);
	const button = useRef<HTMLButtonElement>(null);

	const measureTop = useCallback(() => {
		setTop(
			button.current?.closest("header")?.getBoundingClientRect().bottom ?? 0,
		);
	}, []);

	const closeDrawer = useCallback((focusButton: boolean) => {
		setOpen(false);
		if (focusButton) button.current?.focus();
	}, []);

	// The page behind the open drawer neither scrolls nor takes focus (WCAG
	// 2.4.3, 2.4.11): it is inert, the skip link to it too, and focus moves to
	// the drawer's first item.
	useEffect(() => {
		if (!open) return;
		const previous = document.body.style.overflow;
		document.body.style.overflow = "hidden";
		const behind = [
			...(nav.current
				?.closest(".site")
				?.querySelectorAll<HTMLElement>(
					":scope > .site-skip, :scope > main, :scope > footer, :scope > .a11y",
				) ?? []),
		];
		for (const element of behind) element.inert = true;
		nav.current?.querySelector<HTMLElement>("a, summary")?.focus();
		return () => {
			document.body.style.overflow = previous;
			for (const element of behind) element.inert = false;
		};
	}, [open]);

	// A turned or resized screen changes the header's height under an open drawer.
	useEffect(() => {
		if (!open) return;
		window.addEventListener("resize", measureTop);
		window.addEventListener("orientationchange", measureTop);
		return () => {
			window.removeEventListener("resize", measureTop);
			window.removeEventListener("orientationchange", measureTop);
		};
	}, [open, measureTop]);

	// Called wherever the script closes a group, too: the browser sends `toggle`
	// late, and until then Escape would still find the group to close.
	const syncGroups = useCallback(() => {
		setGroupOpen(Boolean(nav.current?.querySelector("details[open]")));
	}, []);

	// Growing past the drawer's width leaves no drawer to close.
	useEffect(() => {
		const query = window.matchMedia(DESKTOP);
		const onChange = () => {
			setDesktop(query.matches);
			if (query.matches) setOpen(false);
		};
		onChange();
		// A group may have been opened before the script ran.
		syncGroups();
		query.addEventListener("change", onChange);
		return () => query.removeEventListener("change", onChange);
	}, [syncGroups]);

	// One Escape closes the drawer and its open groups together.
	const closeOnEscape = useCallback(() => {
		for (const group of nav.current?.querySelectorAll("details") ?? []) {
			if (!group.open) continue;
			const hadFocus = group.contains(document.activeElement);
			group.open = false;
			if (hadFocus) group.querySelector("summary")?.focus();
		}
		syncGroups();
		if (button.current?.getAttribute("aria-expanded") === "true") {
			closeDrawer(true);
		}
	}, [closeDrawer, syncGroups]);

	// There is something for Escape to close while the drawer is open, or a
	// dropdown: a group in a closed drawer is out of sight.
	const escapable = open || (desktop && groupOpen);
	useEffect(() => {
		if (escapable) return pushEscape(closeOnEscape);
	}, [escapable, closeOnEscape]);

	useEffect(() => {
		const groups = () => [...(nav.current?.querySelectorAll("details") ?? [])];
		const onClick = (event: globalThis.MouseEvent) => {
			const target = event.target as Node;
			for (const group of groups()) {
				if (group.open && !group.contains(target)) group.open = false;
			}
			syncGroups();
		};
		// An open dropdown covers the page under the header (WCAG 2.4.11): it
		// closes once keyboard focus moves to something outside it.
		const onFocusOut = (event: FocusEvent) => {
			const next = event.relatedTarget as Node | null;
			for (const group of groups()) {
				if (group.open && next && !group.contains(next)) group.open = false;
			}
			syncGroups();
		};
		const element = nav.current;
		document.addEventListener("click", onClick);
		element?.addEventListener("focusout", onFocusOut);
		return () => {
			document.removeEventListener("click", onClick);
			element?.removeEventListener("focusout", onFocusOut);
		};
	}, [syncGroups]);

	const onToggle = (event: SyntheticEvent<HTMLDetailsElement>) => {
		const opened = event.currentTarget;
		if (opened.open) {
			for (const group of nav.current?.querySelectorAll("details") ?? []) {
				if (group !== opened) group.open = false;
			}
		}
		syncGroups();
	};

	const onNavClick = (event: MouseEvent<HTMLElement>) => {
		if ((event.target as Element).closest("a")) closeDrawer(false);
	};

	const toggleDrawer = () => {
		if (!open) measureTop();
		setOpen(!open);
	};

	const current = (to: string) => (to === pathname ? "page" : undefined);

	return (
		<>
			{/* biome-ignore lint/a11y/useKeyWithClickEvents: closes the drawer after a link is followed; links have their own keyboard handling. */}
			<nav
				id="menu"
				ref={nav}
				aria-label="Menu utama"
				className="site-nav"
				data-open={open ? "" : undefined}
				style={open ? { top } : undefined}
				onClick={onNavClick}
			>
				<ul className="site-nav-list">
					{keyed(menu, (entry) => entry.label).map(({ key, item: entry }) =>
						entry.children ? (
							<li key={key}>
								<details onToggle={onToggle}>
									<summary
										className={
											entry.children.some((link) => current(link.to))
												? "is-current"
												: undefined
										}
									>
										{entry.label}
										<IconChevron />
									</summary>
									<ul className="site-submenu">
										{entry.children.map((link) => (
											<li key={link.to}>
												<a href={link.to} aria-current={current(link.to)}>
													{link.label}
													{link.hint ? <small>{link.hint}</small> : null}
												</a>
											</li>
										))}
									</ul>
								</details>
							</li>
						) : (
							<li key={key}>
								<a
									href={entry.to}
									aria-current={entry.to ? current(entry.to) : undefined}
								>
									{entry.label}
								</a>
							</li>
						),
					)}
				</ul>
				{serviceUrl || hours ? (
					<div className="site-nav-foot">
						{serviceUrl ? (
							<a
								href={serviceUrl}
								target="_blank"
								rel="noopener"
								className="site-btn site-btn-primary"
							>
								Buka Layanan Desa <IconExternal />
							</a>
						) : null}
						{hours ? <p>Pelayanan kantor desa: {hours}</p> : null}
					</div>
				) : null}
			</nav>
			<div className="site-actions">
				{serviceUrl ? (
					<a
						href={serviceUrl}
						target="_blank"
						rel="noopener"
						className="site-btn site-btn-outline site-service"
					>
						Layanan Desa <IconExternal />
					</a>
				) : null}
				<a
					href="/cari"
					aria-label="Cari"
					className="site-btn site-btn-outline site-icon-link"
				>
					<IconSearch />
				</a>
				<SiteButton
					ref={button}
					variant="icon"
					className="site-menu-btn"
					aria-expanded={open}
					aria-controls="menu"
					aria-label={open ? "Tutup menu" : "Buka menu"}
					onClick={toggleDrawer}
				>
					{open ? <IconClose /> : <IconMenu />}
				</SiteButton>
			</div>
		</>
	);
}
