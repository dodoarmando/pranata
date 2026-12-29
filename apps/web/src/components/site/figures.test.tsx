import { expect, it } from "@rstest/core";
import { renderToStaticMarkup } from "react-dom/server";
import { FigureBars } from "./figures";

const bar = (rows: Parameters<typeof FigureBars>[0]["rows"]) =>
	renderToStaticMarkup(<FigureBars rows={rows} />);

it("draws no bar for a figure in words, which would tell its size", () => {
	const hidden = bar([{ label: "SD", people: { kind: "under_five" } }]);
	expect(hidden).toContain("kurang dari 5");
	expect(hidden).toContain('style="visibility:hidden"');

	const shown = bar([{ label: "SD", people: { kind: "exact", count: 12 } }]);
	expect(shown).toContain('style="background-size:100% 100%"');
	expect(shown).not.toContain("visibility");
});
