import { expect, it } from "@rstest/core";
import { onlyAfterLock, onlyBeforeLock, screenGone } from "./baseline-guard";

const typeAFamily = [undefined, onlyBeforeLock];
const recordAnEvent = [undefined, onlyAfterLock];

it("says where a screen of Data awal leads once somebody locked it", () => {
	expect(screenGone(true, typeAFamily)).toEqual({
		news: "Data awal baru saja dikunci orang lain.",
		to: "/admin/kependudukan/rekap",
		title: "Rekap bulanan",
	});
	expect(screenGone(true, recordAnEvent)).toBeNull();
});

it("says where a screen of after the lock leads once that is undone", () => {
	expect(screenGone(false, recordAnEvent)).toEqual({
		news: "Penguncian baru saja dibatalkan orang lain.",
		to: "/admin/kependudukan/data-awal",
		title: "Data awal",
	});
	expect(screenGone(false, typeAFamily)).toBeNull();
});

it("knows the screens that stay either way", () => {
	expect(screenGone(true, [undefined])).toBeNull();
	expect(screenGone(false, [undefined])).toBeNull();
});
