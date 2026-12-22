import { pluginReact } from "@rsbuild/plugin-react";
import { defineConfig } from "@rstest/core";

export default defineConfig({
	// The automatic JSX runtime, for tests that call a component.
	plugins: [pluginReact()],
	resolve: { alias: { "@": "./src" } },
	// Playwright owns e2e/ (`just e2e`).
	exclude: ["**/node_modules/**", "**/dist/**", "e2e/**"],
});
