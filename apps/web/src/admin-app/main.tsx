import { RouterProvider } from "@tanstack/react-router";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getAdminRouter } from "@/admin-app/router";
import "@/styles/admin.css";

const router = getAdminRouter();
const root = document.getElementById("root");

if (root) {
	createRoot(root).render(
		<StrictMode>
			<RouterProvider router={router} />
		</StrictMode>,
	);
}
