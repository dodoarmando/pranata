import { ApiError } from "@/api/fetcher";
import { messageFor } from "@/lib/errors";

/** Indonesian copy for whatever a Government mutation threw. */
export function errorMessage(error: unknown): string {
	return messageFor(
		error instanceof ApiError ? error.messageCode : "internal_error",
	);
}
