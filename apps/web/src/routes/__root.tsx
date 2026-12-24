import {
	createRootRoute,
	HeadContent,
	Outlet,
	Scripts,
} from "@tanstack/react-router";
import type { ReactNode } from "react";
import { ErrorPage } from "@/components/site/error-page";
import { NONCE_PLACEHOLDER } from "@/lib/nonce";
import { A11Y_PREPAINT } from "@/lib/site/a11y-prepaint";
import "@/styles/site.css";

export const Route = createRootRoute({
	head: () => ({
		meta: [
			{ charSet: "utf-8" },
			{ name: "viewport", content: "width=device-width, initial-scale=1" },
			{ title: "Pranata" },
		],
	}),
	component: RootComponent,
	errorComponent: ErrorPage,
});

function RootComponent() {
	return (
		<RootDocument>
			<Outlet />
		</RootDocument>
	);
}

function RootDocument({ children }: Readonly<{ children: ReactNode }>) {
	return (
		// The pre-paint script sets a font size and classes on <html> before
		// React hydrates it.
		<html lang="id" suppressHydrationWarning>
			<head>
				{/* First in <head>, so stored accessibility settings apply before the
				    first paint (D-09). The server swaps in the response nonce (D-36);
				    browsers hide a nonce from the DOM, hence suppressHydrationWarning. */}
				<script
					nonce={NONCE_PLACEHOLDER}
					suppressHydrationWarning
					// biome-ignore lint/security/noDangerouslySetInnerHtml: a constant from lib/site/a11y-prepaint, no user input.
					dangerouslySetInnerHTML={{ __html: A11Y_PREPAINT }}
				/>
				<HeadContent />
			</head>
			<body>
				{children}
				<Scripts />
			</body>
		</html>
	);
}
