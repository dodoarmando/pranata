import { defineConfig } from "orval";

// Generated output lives in src/api/generated and src/api/public
// (clean-and-rewrite on every run). The hand-written fetch mutator sits one
// level up, outside both overwrite paths.
export default defineConfig({
	pranata: {
		input: "../api/openapi.json",
		output: {
			client: "react-query",
			httpClient: "fetch",
			// Operation paths in the contract already start with /api, so the
			// generated URLs are same-origin relative and need no extra base URL.
			baseUrl: "",
			mode: "tags-split",
			target: "src/api/generated",
			schemas: "src/api/generated/model",
			clean: true,
			override: {
				mutator: { path: "src/api/fetcher.ts", name: "apiFetch" },
				fetch: { includeHttpResponseReturnType: false },
			},
		},
	},
	// The public site's client: plain fetch functions for the public endpoints
	// only, with no react-query, so public pages stay lean (D-08).
	publicClient: {
		input: { target: "../api/openapi.json", filters: { tags: ["public"] } },
		output: {
			client: "fetch",
			baseUrl: "",
			mode: "single",
			target: "src/api/public/client.ts",
			schemas: "src/api/public/model",
			clean: true,
			override: {
				mutator: { path: "src/api/fetcher.ts", name: "apiFetch" },
				fetch: { includeHttpResponseReturnType: false },
			},
		},
	},
});
