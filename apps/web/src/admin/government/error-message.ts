import { ApiError, errorCode } from "@/api/fetcher";
import { messageFor } from "@/lib/errors";

/** Indonesian copy for whatever a Government mutation threw. */
export function errorMessage(error: unknown): string {
	return messageFor(errorCode(error) ?? "internal_error");
}

/** The same for a button, which is pressed again when the line dropped. */
export function actionMessage(error: unknown): string {
	return error instanceof ApiError
		? errorMessage(error)
		: "Koneksi terputus. Coba lagi.";
}
