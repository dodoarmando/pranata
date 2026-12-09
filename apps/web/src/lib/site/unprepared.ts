import { errorCode } from "@/api/fetcher";

// The plain-text answer of the server routes (sitemap, feed, robots) before
// the Village exists.
export function unprepared(): Response {
	return new Response("Situs desa belum disiapkan.\n", {
		status: 503,
		headers: { "content-type": "text/plain; charset=utf-8" },
	});
}

// Runs `load` and answers `null` when the Village does not exist yet; any
// other error propagates.
export async function ifPrepared<T>(load: () => Promise<T>): Promise<T | null> {
	try {
		return await load();
	} catch (error) {
		if (errorCode(error) === "village_not_initialized") return null;
		throw error;
	}
}
