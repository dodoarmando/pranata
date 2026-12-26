// How much of the demo content an Installation may take, by whose residents it
// may hold (D-65).
import type { SessionInfo } from "../../src/api/generated/model";

export type DemoScope = "refuse" | "website" | "everything";

export function demoScope({
	resident_data,
}: Pick<SessionInfo, "resident_data">): DemoScope {
	if (resident_data === "demo") return "everything";
	if (resident_data === "off") return "website";
	// A real village, and whatever a later release may add.
	return "refuse";
}
