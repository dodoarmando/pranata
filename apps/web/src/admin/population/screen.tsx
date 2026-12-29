import { useQueryClient } from "@tanstack/react-query";
import { useRouteContext } from "@tanstack/react-router";
import { type ReactNode, useEffect } from "react";
import { AdminPage, PageError } from "@/admin/page";
import { rememberClient } from "@/admin/population/forget";
import { LockWatch } from "@/admin/population/lock-watch";
import { RequirePermission } from "@/admin/require-permission";
import type { Permission } from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { messageFor } from "@/lib/errors";

interface Head {
	title: ReactNode;
	description?: ReactNode;
	actions?: ReactNode;
	// As in `AdminPage`.
	wide?: boolean;
	children: ReactNode;
}

/**
 * The frame of every screen about residents. What `title`, `description`,
 * `actions` and `children` read from the API they read themselves, so nothing
 * is asked for without the Permission.
 */
export function PopulationScreen({
	permission,
	...head
}: Readonly<Head & { permission: Permission }>) {
	return (
		<RequirePermission permission={permission}>
			<Frame {...head} />
		</RequirePermission>
	);
}

function Frame({ title, children, ...head }: Readonly<Head>) {
	const { session } = useRouteContext({ from: "/admin" });
	const client = useQueryClient();
	useEffect(() => rememberClient(client), [client]);

	if (session.resident_data === "off") {
		return (
			// Not `title`, which may read the API.
			<AdminPage title="Kependudukan">
				<PageError>{messageFor("resident_data_disabled")}</PageError>
			</AdminPage>
		);
	}
	return (
		<AdminPage
			title={
				session.resident_data === "demo" ? (
					<span className="flex flex-wrap items-center gap-x-3 gap-y-1">
						{title}
						<Badge variant="warning" className="tracking-normal">
							Data contoh
						</Badge>
					</span>
				) : (
					title
				)
			}
			{...head}
		>
			<LockWatch />
			{children}
		</AdminPage>
	);
}
