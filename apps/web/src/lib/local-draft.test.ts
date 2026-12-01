import { afterEach, beforeEach, describe, expect, it } from "@rstest/core";
import {
	clearLocalDraft,
	clearUserDrafts,
	readLocalDraft,
	saveLocalDraft,
} from "./local-draft";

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
	get length() {
		return this.items.size;
	}
	key(index: number) {
		return [...this.items.keys()][index] ?? null;
	}
}

const USER = "user-a";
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
		saveLocalDraft(KEY, { vision: "Maju" }, "2026-12-02T01:00:00Z", USER);
		const draft = readLocalDraft<{ vision: string }>(KEY, USER);
		expect(draft?.value).toEqual({ vision: "Maju" });
		expect(draft?.baseToken).toBe("2026-12-02T01:00:00Z");
		expect(Number.isNaN(Date.parse(draft?.savedAt ?? ""))).toBe(false);
	});

	it("clears a draft", () => {
		saveLocalDraft(KEY, 1, "t", USER);
		clearLocalDraft(KEY);
		expect(readLocalDraft(KEY, USER)).toBeNull();
	});

	it("reads a corrupted entry as nothing", () => {
		storage.setItem(KEY, "{not json");
		expect(readLocalDraft(KEY, USER)).toBeNull();
		storage.setItem(KEY, JSON.stringify({ value: 1 }));
		expect(readLocalDraft(KEY, USER)).toBeNull();
	});

	it("does not offer a draft written by another user, and drops it", () => {
		saveLocalDraft(KEY, "secret", "t", "user-a");
		expect(readLocalDraft(KEY, "user-b")).toBeNull();
		expect(storage.getItem(KEY)).toBeNull();
	});

	it("clears only the signing-out user's drafts", () => {
		saveLocalDraft("pranata:draft:profil:desa", 1, "t", "user-a");
		saveLocalDraft("pranata:draft:berita:7", 2, "t", "user-a");
		saveLocalDraft("pranata:draft:berita:8", 3, "t", "user-b");
		storage.setItem("other:key", "keep");
		clearUserDrafts("user-a");
		expect([...storage.items.keys()].sort()).toEqual([
			"other:key",
			"pranata:draft:berita:8",
		]);
	});

	it("does not throw when storage is unavailable", () => {
		Reflect.deleteProperty(globalThis, "localStorage");
		expect(() => saveLocalDraft(KEY, 1, "t", USER)).not.toThrow();
		expect(readLocalDraft(KEY, USER)).toBeNull();
		expect(() => clearLocalDraft(KEY)).not.toThrow();
	});
});
