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

// The latest year's totals and each bidang's share of spending, drawn as CSS
// bars: no chart library (D-08).
export function ApbdesSummary({ apbdes, zone }: ApbdesSummaryProps) {
	if (!apbdes) return null;
	const { totals, version } = apbdes;
	return (
		<HomeSection
			id="apbdes-judul"
			title={`APBDes ${apbdes.fiscal_year}`}
			more={["/apbdes", "Rincian APBDes"]}
			className="home-budget"
		>
			<p>
				Versi {version.number}, ditetapkan {longDate(version.adopted_on, zone)}.
			</p>
			<div className="home-budget-grid">
				<dl className="home-stats">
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
				<div className="home-bars">
					<h3>Belanja per bidang</h3>
					{keyed(apbdes.spending_shares, (share) => share.line).map(
						({ key, item: { line, basis_points } }) => (
							<div key={key}>
								<p>
									{BIDANG[line] ?? line}
									<b>{decimal(basis_points / 100)}%</b>
								</p>
								<i style={{ backgroundSize: `${basis_points / 100}% 100%` }} />
							</div>
						),
					)}
				</div>
			</div>
		</HomeSection>
	);
}
