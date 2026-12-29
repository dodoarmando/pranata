import { expect, it } from "@rstest/core";
import { QueryClient } from "@tanstack/react-query";
import {
	forgetPopulation,
	onForget,
	PINNED,
	refreshPopulation,
	rememberClient,
} from "./forget";

const PROGRESS = ["/api/admin/population/progress"];
const REVEAL = ["/api/admin/population/families/1/reveal"];
const LISTS = ["/api/admin/population/lists"];
const FAMILY = "/api/admin/population/families/1";
const TREE = ["/api/admin/region/tree"];

it("forgets every answer about residents, and what a module keeps", () => {
	const client = new QueryClient();
	for (const key of [PROGRESS, REVEAL, TREE]) client.setQueryData(key, "data");
	client.getMutationCache().build(client, { mutationKey: ["createFamily"] });
	let kept: string | null = "Sutrisno";
	onForget(() => {
		kept = null;
	});
	rememberClient(client);

	forgetPopulation();

	expect(client.getQueryData(PROGRESS)).toBeUndefined();
	expect(client.getQueryData(REVEAL)).toBeUndefined();
	expect(client.getQueryData(TREE)).toBe("data");
	expect(client.getMutationCache().getAll()).toEqual([]);
	expect(kept).toBeNull();
});

// Revealing a Family again would leave an Audit Entry nobody asked for.
it("reads the counts again after a change, and never the numbers", () => {
	const client = new QueryClient();
	for (const key of [PROGRESS, REVEAL, LISTS]) client.setQueryData(key, "data");
	refreshPopulation(client);
	const stale = (key: string[]) => client.getQueryState(key)?.isInvalidated;
	expect(stale(PROGRESS)).toBe(true);
	expect(stale(REVEAL)).toBe(false);
	expect(stale(LISTS)).toBe(false);
});

it("leaves a form the Family that it was filled in for", () => {
	const client = new QueryClient();
	client.setQueryData([FAMILY], "data");
	client.setQueryData([FAMILY, PINNED], "data");
	refreshPopulation(client);
	expect(client.getQueryState([FAMILY])?.isInvalidated).toBe(true);
	expect(client.getQueryState([FAMILY, PINNED])?.isInvalidated).toBe(false);
});
