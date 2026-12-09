import { useEffect, useRef, useState } from "react";
import { IconClose } from "@/components/site/icons/close";
import { SiteButton } from "@/components/ui/site";
import {
	type A11yFlag,
	type A11yState,
	applyA11y,
	readA11y,
	saveA11y,
} from "@/lib/site/a11y";

const SIZES: {
	text: string;
	label: string;
	size: A11yState["size"];
	fontSize: string;
}[] = [
	{ text: "A−", label: "Teks kecil", size: "87.5%", fontSize: "0.8125rem" },
	{ text: "A", label: "Teks normal", size: undefined, fontSize: "0.9375rem" },
	{ text: "A+", label: "Teks besar", size: "112.5%", fontSize: "1.0625rem" },
	{
		text: "A++",
		label: "Teks sangat besar",
		size: "125%",
		fontSize: "1.1875rem",
	},
];

const SWITCHES: { flag: A11yFlag; label: string; hint: string }[] = [
	{
		flag: "contrast",
		label: "Kontras tinggi",
		hint: "Teks lebih tegas, latar polos",
	},
	{
		flag: "solid",
		label: "Matikan efek kaca",
		hint: "Permukaan solid, tanpa transparansi",
	},
	{
		flag: "underline",
		label: "Garis bawahi tautan",
		hint: "Tautan lebih mudah dikenali",
	},
	{
		flag: "spacing",
		label: "Jarak teks lebih lega",
		hint: "Baris dan huruf lebih renggang",
	},
];

type A11yPanelProps = { open: boolean; onClose: () => void };

// The accessibility settings (D-09), loaded by A11yLauncher on demand. Each
// change applies to <html> at once and is stored on this device.
export function A11yPanel({ open, onClose }: A11yPanelProps) {
	const [state, setState] = useState<A11yState>(readA11y);
	const closeButton = useRef<HTMLButtonElement>(null);

	useEffect(() => {
		if (open) closeButton.current?.focus();
	}, [open]);

	useEffect(() => {
		if (!open) return;
		const onKeyDown = (event: KeyboardEvent) => {
			if (event.key === "Escape") onClose();
		};
		document.addEventListener("keydown", onKeyDown);
		return () => document.removeEventListener("keydown", onKeyDown);
	}, [open, onClose]);

	const update = (next: A11yState) => {
		setState(next);
		applyA11y(next, document.documentElement);
		saveA11y(next);
	};

	return (
		<section
			id="a11y-panel"
			className="a11y-panel"
			aria-labelledby="a11y-title"
			inert={!open}
		>
			<div className="a11y-head">
				<h2 id="a11y-title">Aksesibilitas</h2>
				<SiteButton
					ref={closeButton}
					variant="icon"
					className="a11y-close"
					aria-label="Tutup pengaturan aksesibilitas"
					onClick={onClose}
				>
					<IconClose />
				</SiteButton>
			</div>
			<fieldset className="a11y-group">
				<legend className="a11y-label">Ukuran teks</legend>
				<div className="a11y-sizes">
					{SIZES.map((option) => (
						<SiteButton
							key={option.text}
							variant="outline"
							aria-pressed={state.size === option.size}
							aria-label={option.label}
							style={{ fontSize: option.fontSize }}
							onClick={() => update({ ...state, size: option.size })}
						>
							{option.text}
						</SiteButton>
					))}
				</div>
			</fieldset>
			<fieldset className="a11y-group">
				<legend className="a11y-label">Tampilan</legend>
				{SWITCHES.map((option) => (
					<SiteButton
						key={option.flag}
						variant="outline"
						role="switch"
						className="a11y-switch"
						aria-checked={Boolean(state[option.flag])}
						onClick={() =>
							update({ ...state, [option.flag]: !state[option.flag] })
						}
					>
						<span>
							<b>{option.label}</b>
							<small>{option.hint}</small>
						</span>
						<i aria-hidden="true" />
					</SiteButton>
				))}
			</fieldset>
			<div className="a11y-foot">
				<span>Pengaturan tersimpan di perangkat ini.</span>
				<SiteButton
					variant="ghost"
					className="a11y-reset"
					onClick={() => update({})}
				>
					Atur ulang
				</SiteButton>
			</div>
		</section>
	);
}
