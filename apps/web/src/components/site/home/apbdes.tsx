import type { PublicApbdes } from "@/api/public/model";
import { formatRupiah } from "@/lib/rupiah";
import { decimal, longDate } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";
import { HomeSection } from "./section";

// The spending lines' bidang, as `spending_shares` names them.
const BIDANG: Record<string, string> = {
	"spending.governance": "Penyelenggaraan Pemerintahan Desa",
	"spending.development": "Pelaksanaan Pembangunan Desa",
	"spending.community": "Pembinaan Kemasyarakatan",
	"spending.empowerment": "Pemberdayaan Masyarakat",
	"spending.emergency": "Penanggulangan Bencana, Darurat dan Mendesak",
};

type ApbdesSummaryProps = { apbdes: PublicApbdes | null; zone: string };

// The latest year's totals to the rupiah, as a ledger, and each bidang's
// share of spending, drawn as CSS bars: no chart library (D-08).
export function ApbdesSummary({ apbdes, zone }: ApbdesSummaryProps) {
	if (!apbdes) return null;
	const { totals, version } = apbdes;
	return (
		<HomeSection
			id="apbdes-judul"
			title={`APBDes ${apbdes.fiscal_year}`}
			note={`Versi ${version.number === 1 ? "awal" : "Perubahan"}, ditetapkan ${longDate(version.adopted_on, zone)}.`}
			more={["/apbdes", "Rincian APBDes"]}
			className="is-stone"
		>
			<dl className="home-ledger">
				<div>
					<dt>Pendapatan</dt>
					<dd>{formatRupiah(totals.income)}</dd>
				</div>
				<div>
					<dt>Belanja</dt>
					<dd>{formatRupiah(totals.spending)}</dd>
				</div>
				<div>
					<dt>Pembiayaan netto</dt>
					<dd>{formatRupiah(totals.net_financing)}</dd>
				</div>
			</dl>
			<h3>Belanja per bidang</h3>
			<ul className="home-bars">
				{keyed(apbdes.spending_shares, (share) => share.line).map(
					({ key, item: { line, basis_points } }) => (
						<li key={key}>
							<span>{BIDANG[line] ?? line}</span>
							<b>{decimal(basis_points / 100)}%</b>
							{/* The number says it; the bar only shows it. */}
							<i
								aria-hidden="true"
								style={{ backgroundSize: `${basis_points / 100}% 100%` }}
							/>
						</li>
					),
				)}
			</ul>
		</HomeSection>
	);
}
