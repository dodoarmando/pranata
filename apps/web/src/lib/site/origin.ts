import { createIsomorphicFn } from "@tanstack/react-start";

// The Installation's public origin, for canonical and Open Graph URLs. The
// server reads PRANATA_PUBLIC_ORIGIN (the same value the API gets); the
// browser already knows it.
export const siteOrigin: () => string = createIsomorphicFn()
	.server(() => {
		const origin = process.env.PRANATA_PUBLIC_ORIGIN;
		if (!origin) {
			throw new Error("PRANATA_PUBLIC_ORIGIN is not set");
		}
		return origin.replace(/\/+$/, "");
	})
	.client(() => window.location.origin);
