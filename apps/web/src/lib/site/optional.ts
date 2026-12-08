import { ApiError } from "@/api/fetcher";

// A public loader's API call where a 404 means "nothing to show": the site is
// not set up yet (`village_not_initialized`, the layout then answers 503) or
// the section is empty (`welcome_empty`, `apbdes_year_not_found`). The section
// is then hidden (D-58). Any other error is thrown, so a degraded page is
// never rendered or cached.
export async function optional<T>(answer: Promise<T>): Promise<T | null> {
	try {
		return await answer;
	} catch (error) {
		if (error instanceof ApiError && error.status === 404) return null;
		throw error;
	}
}
