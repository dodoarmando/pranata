import AxeBuilder from "@axe-core/playwright";
import { errors, type Page } from "@playwright/test";

const AXE_TAGS = ["wcag2a", "wcag2aa", "wcag21aa", "wcag22aa"];

// Runs axe with the project's WCAG tag set. It first waits (at most 5 s) until
// nothing is animating, so a menu that is closing or a dialog that is opening
// cannot be caught half-transparent (which reads as a false contrast failure).
// An animation that never ends (a spinner) must not stall the run: the wait
// times out and axe analyses anyway.
export async function analyzeAxe(page: Page) {
	await page
		.waitForFunction(
			() => document.getAnimations().every((a) => a.playState !== "running"),
			null,
			{ timeout: 5_000 },
		)
		.catch((error: unknown) => {
			if (!(error instanceof errors.TimeoutError)) throw error;
		});
	return new AxeBuilder({ page }).withTags(AXE_TAGS).analyze();
}
