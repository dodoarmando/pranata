import { ApiError, errorCode } from "@/api/fetcher";
import { messageFor } from "@/lib/errors";

/** The first message of each field a refused write names, by field. */
export function fieldMessages(error: unknown): Record<string, string> {
	const messages: Record<string, string> = {};
	if (error instanceof ApiError) {
		for (const item of error.problem?.errors ?? []) {
			messages[item.field] ??= messageFor(item.code);
		}
	}
	return messages;
}

/** The copy for a refused write: the code of its first field, or its own. */
export function failureMessage(error: unknown): string {
	return messageFor(errorCode(error) ?? "internal_error");
}
