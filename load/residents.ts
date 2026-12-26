// Times search and prints with the 6,000 Residents of residents.sql (D-75,
// D-87), against a server that already holds them: load/residents.sh runs it.
//   PRANATA_API_PID=<the API's process> bun load/residents.ts
// PRANATA_LOAD_ORIGIN, PRANATA_LOAD_USERNAME and PRANATA_LOAD_PASSWORD point
// it at another server than the e2e pod, with a User who may read residents and
// their numbers. Exits 1 when a limit is broken or the API's memory cannot be
// read.
import { readFileSync } from "node:fs";
import {
	ORIGIN,
	SEED_ADMIN_PASSWORD,
	SEED_ADMIN_USERNAME,
} from "../apps/web/e2e/stack";
import { SeedClient } from "../apps/web/seed/client";
import {
	getConfirmSudoUrl,
	getLogoutUrl,
} from "../apps/web/src/api/generated/auth/auth";
import type {
	Progress,
	ResidentFilter,
	ResidentNumbers,
	ResidentPage,
	ResidentRow,
} from "../apps/web/src/api/generated/model";
import {
	getGetPopulationProgressUrl,
	getPrintResidentsUrl,
	getRevealResidentUrl,
	getSearchResidentsUrl,
} from "../apps/web/src/api/generated/population/population";

// The Hamlet of residents.sql that holds 2,000 of them.
const HAMLET = "Uji Beban 1";
const SEARCHES = 50;
const SEARCH_P95_MS = 300;
const PRINT_MS = 20_000;
const PRINT_MEMORY_MB = 300;

const password = process.env.PRANATA_LOAD_PASSWORD ?? SEED_ADMIN_PASSWORD;
const broken: string[] = [];

/** A figure of the API's process, in MB. Throws when it cannot be read. */
function memory(field: "VmRSS" | "VmHWM"): number {
	const pid = process.env.PRANATA_API_PID;
	if (!pid) throw new Error("load: set PRANATA_API_PID");
	const status = readFileSync(`/proc/${pid}/status`, "utf8");
	if (!/^Name:\s+pranata$/m.test(status)) {
		throw new Error(`load: process ${pid} is not the API`);
	}
	const found = new RegExp(`^${field}:\\s+(\\d+) kB$`, "m").exec(status);
	if (!found) throw new Error(`load: no ${field} of process ${pid}`);
	return Number(found[1]) / 1024;
}

async function timed<T>(work: () => Promise<T>): Promise<[number, T]> {
	const start = performance.now();
	const answer = await work();
	return [performance.now() - start, answer];
}

function search(
	api: SeedClient,
	filter: ResidentFilter,
	page = 1,
): Promise<ResidentPage> {
	return api.post(getSearchResidentsUrl(), { filter, page });
}

/** One search after the other, as one person types them. */
async function searches(
	api: SeedClient,
	what: string,
	filters: ResidentFilter[],
): Promise<number[]> {
	const times: number[] = [];
	let found = 0;
	for (const filter of filters) {
		const [time, page] = await timed(() => search(api, filter));
		times.push(time);
		found += page.total;
	}
	// A search that finds nobody would be fast for the wrong reason.
	if (found === 0) throw new Error(`load: the searches ${what} found nobody`);
	report(what, times);
	return times;
}

function report(what: string, times: number[]): void {
	const sorted = [...times].sort((a, b) => a - b);
	const at = (share: number) =>
		sorted[Math.ceil(sorted.length * share) - 1] as number;
	const p95 = at(0.95);
	console.log(
		`load: ${times.length} searches ${what}: median ${at(0.5).toFixed(0)} ms, p95 ${p95.toFixed(0)} ms, slowest ${at(1).toFixed(0)} ms`,
	);
	if (p95 >= SEARCH_P95_MS) {
		broken.push(`searches ${what}: p95 is ${p95.toFixed(0)} ms`);
	}
}

async function print(
	api: SeedClient,
	what: string,
	filter: ResidentFilter,
): Promise<void> {
	// Each asks for the numbers, the widest list there is.
	const [time, pdf] = await timed(() =>
		api.download(getPrintResidentsUrl(), { filter, with_numbers: true }),
	);
	if (new TextDecoder().decode(pdf.slice(0, 5)) !== "%PDF-") {
		throw new Error(`load: the print of ${what} is no PDF`);
	}
	console.log(
		`load: the print of ${what}: ${(time / 1000).toFixed(1)} s, ${(pdf.byteLength / 1024).toFixed(0)} kB`,
	);
	if (time > PRINT_MS) {
		broken.push(`the print of ${what} took ${(time / 1000).toFixed(1)} s`);
	}
}

async function main(): Promise<void> {
	// Fails now, not after the searches, when the memory cannot be read.
	memory("VmRSS");
	const api = await SeedClient.signIn({
		origin: process.env.PRANATA_LOAD_ORIGIN ?? ORIGIN,
		username: process.env.PRANATA_LOAD_USERNAME ?? SEED_ADMIN_USERNAME,
		password,
		insecureTls: true,
	});
	const progress = await api.get<Progress>(getGetPopulationProgressUrl());
	const hamlet = progress.rts.find((rt) => rt.place.hamlet === HAMLET);
	if (!hamlet) throw new Error(`load: residents.sql is not in this database`);
	const hamletId = hamlet.place.hamlet_id;

	// People to look for, from all over the alphabet.
	const everyone = (await search(api, {})).total;
	console.log(`load: ${everyone} Residents, ${progress.families} Families`);
	const people: ResidentRow[] = [];
	for (let n = 0; n < SEARCHES; n++) {
		const page = await search(
			api,
			{ hamlet_id: hamletId },
			1 + Math.floor((n * 40) / SEARCHES),
		);
		people.push(page.residents[n % page.residents.length] as ResidentRow);
	}
	const niks: string[] = [];
	for (const person of people) {
		const { nik } = await api.post<ResidentNumbers>(
			getRevealResidentUrl(person.id),
		);
		if (nik) niks.push(nik);
	}

	const times = [
		...(await searches(
			api,
			"by part of a name",
			// The second name, or all but the first letters of it.
			people.map(({ name }, n) => ({
				text: n % 2 ? name.split(" ").at(-1) : name.slice(0, -2),
			})),
		)),
		...(await searches(
			api,
			"with a typo",
			// One letter left out of the middle.
			people.map(({ name }) => {
				const at = Math.floor(name.length / 2);
				return { text: name.slice(0, at) + name.slice(at + 1) };
			}),
		)),
		...(await searches(
			api,
			"by full NIK",
			niks.map((text) => ({ text })),
		)),
		...(await searches(
			api,
			"with three filters",
			people.map((_, n) => ({
				hamlet_id: hamletId,
				sex: n % 2 ? "female" : "male",
				age_from: n % 30,
			})),
		)),
	];
	report("in all", times);

	const before = memory("VmRSS");
	await api.post(getConfirmSudoUrl(), { password });
	await print(api, `the Hamlet "${HAMLET}"`, { hamlet_id: hamletId });
	await print(api, "the whole Village", {});
	// The highest the process has been, so what the prints added at most.
	const peak = memory("VmHWM");
	const added = peak - before;
	console.log(
		`load: the API's memory: ${before.toFixed(0)} MB before the prints, ${peak.toFixed(0)} MB at its highest, ${added.toFixed(0)} MB added`,
	);
	if (added > PRINT_MEMORY_MB) {
		broken.push(`the prints added ${added.toFixed(0)} MB`);
	}

	await api.post(getLogoutUrl());
	if (broken.length > 0) {
		throw new Error(`load: over the limit: ${broken.join("; ")}`);
	}
}

await main();
