import { useRouteContext } from "@tanstack/react-router";
import { LockIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { Permission } from "@/api/generated/model";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { can } from "@/lib/permissions";

// Wraps an admin screen. Without the Permission the screen is never mounted,
// so its data hooks do not run. No redirect: the URL stays where it is.
export function RequirePermission({
	permission,
	children,
}: Readonly<{ permission: Permission; children: ReactNode }>) {
	const { session } = useRouteContext({ from: "/admin" });
	if (!can(session, permission)) {
		return (
			<Alert className="mx-auto max-w-6xl">
				<LockIcon aria-hidden="true" />
				<AlertTitle>
					Anda tidak memiliki hak akses untuk halaman ini.
				</AlertTitle>
				<AlertDescription>
					Minta administrator menambahkannya ke peran Anda.
				</AlertDescription>
			</Alert>
		);
	}
	return children;
}
