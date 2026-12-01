import { afterEach, beforeEach, describe, expect, it } from "@rstest/core";
import { clearLocalDraft, readLocalDraft, saveLocalDraft } from "./local-draft";

class MemoryStorage {
	items = new Map<string, string>();
	getItem(key: string) {
		return this.items.get(key) ?? null;
	}
	setItem(key: string, value: string) {
		this.items.set(key, value);
	}
	removeItem(key: string) {
		this.items.delete(key);
	}
}

const KEY = "pranata:draft:profil:desa";
const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
let storage: MemoryStorage;

beforeEach(() => {
	storage = new MemoryStorage();
	Object.defineProperty(globalThis, "localStorage", {
		value: storage,
		configurable: true,
	});
});
afterEach(() => {
	if (original) Object.defineProperty(globalThis, "localStorage", original);
	else Reflect.deleteProperty(globalThis, "localStorage");
});

describe("local draft", () => {
	it("reads back what was saved with its base token and time", () => {
		saveLocalDraft(KEY, { vision: "Maju" }, "2026-12-02T01:00:00Z");
		const draft = readLocalDraft<{ vision: string }>(KEY);
		expect(draft?.value).toEqual({ vision: "Maju" });
		expect(draft?.baseToken).toBe("2026-12-02T01:00:00Z");
		expect(Number.isNaN(Date.parse(draft?.savedAt ?? ""))).toBe(false);
	});

	it("clears a draft", () => {
		saveLocalDraft(KEY, 1, "t");
		clearLocalDraft(KEY);
		expect(readLocalDraft(KEY)).toBeNull();
	});

	it("reads a corrupted entry as nothing", () => {
		storage.setItem(KEY, "{not json");
		expect(readLocalDraft(KEY)).toBeNull();
		storage.setItem(KEY, JSON.stringify({ value: 1 }));
		expect(readLocalDraft(KEY)).toBeNull();
	});

	it("does not throw when storage is unavailable", () => {
		Reflect.deleteProperty(globalThis, "localStorage");
		expect(() => saveLocalDraft(KEY, 1, "t")).not.toThrow();
		expect(readLocalDraft(KEY)).toBeNull();
		expect(() => clearLocalDraft(KEY)).not.toThrow();
	});
});
