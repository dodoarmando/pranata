import { IconBuilding } from "@/components/site/icons/building";
import { IconCalendar } from "@/components/site/icons/calendar";
import { IconFile } from "@/components/site/icons/file";
import { IconNews } from "@/components/site/icons/news";
import { IconPhone } from "@/components/site/icons/phone";
import { IconUsers } from "@/components/site/icons/users";
import { HomeSection } from "./section";

// Fixed and always shown: six, so no grid of them has an odd one out.
const TILES = [
	["/profil", IconBuilding, "Profil desa", "Sejarah, visi dan misi, wilayah."],
	[
		"/pemerintahan",
		IconUsers,
		"Pemerintahan",
		"Kepala desa, perangkat, dan BPD.",
	],
	["/berita", IconNews, "Berita", "Kabar terbaru dari desa."],
	["/agenda", IconCalendar, "Agenda", "Kegiatan yang akan datang."],
	["/dokumen", IconFile, "Dokumen", "Peraturan, rencana, dan laporan."],
	["/kontak", IconPhone, "Kontak", "Nomor darurat dan layanan."],
] as const;

export function Tiles() {
	return (
		<HomeSection
			id="akses-judul"
			title="Akses cepat"
			hiddenTitle
			className="home-access"
		>
			<ul className="home-tiles">
				{TILES.map(([to, Icon, title, text]) => (
					<li key={to}>
						<a href={to}>
							<span className="home-icon">
								<Icon />
							</span>
							<h3>{title}</h3>
							<p>{text}</p>
						</a>
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
