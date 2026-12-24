import { useQuery } from "@tanstack/react-query";
import { type ComponentProps, useId } from "react";
import {
	getListPublicPagesQueryKey,
	listPublicPages,
} from "@/api/generated/public/public";
import { Input } from "@/components/ui/input";
import { SITE_PAGES, toSiteAddress } from "@/lib/site-address";

// An address on the village's site. Its pages, the village's own included,
// are offered by name, and a whole address pasted from the browser's bar is
// cut to the part after the site's name.
export function SiteAddressInput({
	onValue,
	...props
}: Omit<ComponentProps<typeof Input>, "onChange" | "list"> &
	Readonly<{ onValue: (address: string) => void }>) {
	const list = useId();
	const pages = useQuery({
		queryKey: getListPublicPagesQueryKey(),
		queryFn: ({ signal }) => listPublicPages({ signal }),
	});
	return (
		<>
			<Input
				{...props}
				type="text"
				inputMode="url"
				autoComplete="off"
				list={list}
				onChange={(event) =>
					onValue(toSiteAddress(event.target.value, window.location.origin))
				}
			/>
			<datalist id={list}>
				{SITE_PAGES.map(({ address, label }) => (
					<option key={address} value={address}>
						{label}
					</option>
				))}
				{(pages.data ?? []).map((page) => (
					<option key={page.slug} value={`/halaman/${page.slug}`}>
						{page.title}
					</option>
				))}
			</datalist>
		</>
	);
}
