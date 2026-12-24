import { useQuery } from "@tanstack/react-query";
import { useLayoutEffect } from "react";
import { initials } from "@/admin/session";
import type { VillageProfile } from "@/api/generated/model";
import {
	getGetPublicVillageQueryKey,
	getPublicVillage,
} from "@/api/generated/public/public";
import { pickVariant } from "@/lib/media";

const LOGO_WIDTH = 64;

// The Village whose admin this is; undefined before the Setup Wizard is done.
export function useVillage(): VillageProfile | undefined {
	// Not the generated hook: the public home shares that module, and a hook
	// used here would pull react-query into the public bundle.
	return useQuery({
		queryKey: getGetPublicVillageQueryKey(),
		queryFn: ({ signal }) => getPublicVillage({ signal }),
	}).data;
}

// The admin app takes the Village's own colour, as the public site does. Set on
// the document, so dialogs and menus, which render outside the page, have it
// too. The API keeps it at 4.5:1 on white.
export function useVillageColour(): void {
	const colour = useVillage()?.settings.primary_colour;
	useLayoutEffect(() => {
		if (!colour) return;
		const { style } = document.documentElement;
		style.setProperty("--primary", colour);
		return () => {
			style.removeProperty("--primary");
		};
	}, [colour]);
}

// Whose admin this is: the Village's logo, or its initials while it has none,
// and its name.
export function VillageMark({
	village,
}: Readonly<{ village: VillageProfile | undefined }>) {
	const logo = pickVariant(village?.settings.logo?.variants ?? [], LOGO_WIDTH);
	return (
		<>
			{logo ? (
				<img src={logo.url} alt="" className="size-8 shrink-0 object-contain" />
			) : (
				<span
					aria-hidden="true"
					className="grid size-8 shrink-0 place-items-center rounded-full bg-primary text-sm font-medium text-primary-foreground"
				>
					{initials(village?.name ?? "Pranata")}
				</span>
			)}
			<span className="grid min-w-0 leading-tight">
				<span className="truncate font-semibold">
					{village ? `Desa ${village.name}` : "Pranata"}
				</span>
				<span className="truncate text-xs text-muted-foreground">
					Admin desa
				</span>
			</span>
		</>
	);
}
