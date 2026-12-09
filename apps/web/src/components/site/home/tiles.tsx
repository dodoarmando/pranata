import { IconBuilding } from "@/components/site/icons/building";
import { IconCalendar } from "@/components/site/icons/calendar";
import { IconFile } from "@/components/site/icons/file";
import { IconNews } from "@/components/site/icons/news";
import { IconUsers } from "@/components/site/icons/users";
import { HomeSection } from "./section";

// The prototype's fixed tiles, always shown.
const TILES = [
	[
		"/profil",
		IconBuilding,
		"Profil Desa",
		"Sejarah, visi-misi, wilayah, dan potensi desa.",
	],
	[
		"/pemerintahan",
		IconUsers,
		"Pemerintahan",
		"Kepala desa, perangkat, dan anggota BPD.",
	],
	["/berita", IconNews, "Berita", "Kabar dan pengumuman terbaru dari desa."],
	[
		"/agenda",
		IconCalendar,
		"Agenda Kegiatan",
		"Jadwal kegiatan desa yang akan datang.",
	],
	[
		"/dokumen",
		IconFile,
		"Dokumen",
		"Peraturan desa, rencana, dan laporan resmi.",
	],
] as const;

export function Tiles() {
	return (
		<HomeSection id="akses-judul" title="Akses cepat" hiddenTitle>
			<ul className="home-tiles">
				{TILES.map(([to, Icon, title, text]) => (
					<li key={to}>
						<a href={to} className="home-card">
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
