// Times search with the 6,000 Residents of residents.sql, then locks the
// Baseline, records 200 events and times the recap and the books on them (D-75,
// D-87), against a server that already holds them: load/residents.sh runs it.
//   PRANATA_API_PID=<the API's process> bun load/residents.ts
// PRANATA_LOAD_ORIGIN, PRANATA_LOAD_USERNAME and PRANATA_LOAD_PASSWORD point
// it at another server than the e2e pod, with a User who may read residents and
// their numbers, and change and lock them. Exits 1 when a limit is broken or
// the API's memory cannot be read. The lines from "figures:" on are for the pull
// request.
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import {
	ORIGIN,
	SEED_ADMIN_PASSWORD,
	SEED_ADMIN_USERNAME,
} from "../apps/web/e2e/stack";
import { changeDay } from "../apps/web/seed/changes";
import { SeedClient } from "../apps/web/seed/client";
import { lockBaseline } from "../apps/web/seed/lock";
import {
	getConfirmSudoUrl,
	getLogoutUrl,
} from "../apps/web/src/api/generated/auth/auth";
import type {
	ArrivalInput,
	BirthInput,
	ChangeDetail,
	DeathInput,
	DepartureInput,
	FamilyDetail,
	FamilyPage,
	Four,
	MonthDetail,
	PopulationStatus,
	Progress,
	ResidentFilter,
	ResidentNumbers,
	ResidentPage,
	ResidentRow,
} from "../apps/web/src/api/generated/model";
import {
	getGetFamilyUrl,
	getGetMonthUrl,
	getGetPopulationProgressUrl,
	getGetPopulationStatusUrl,
	getPrintMutationsUrl,
	getPrintRecapUrl,
	getPrintResidentRegisterUrl,
	getPrintResidentsUrl,
	getRecordArrivalUrl,
	getRecordBirthUrl,
	getRecordDeathUrl,
	getRecordDepartureUrl,
	getRevealResidentUrl,
	getSearchFamiliesUrl,
	getSearchResidentsUrl,
} from "../apps/web/src/api/generated/population/population";

// The Hamlet of residents.sql that holds 2,000 of them.
const HAMLET = "Uji Beban 1";
const SEARCHES = 50;
// What residents.sql loads: the figures the limits are stated for.
const RESIDENTS = 6_000;
const IN_HAMLET = 2_000;
// A list of people is far larger than this for each of them; a page that only
// says something went wrong is not.
const PDF_BYTES_PER_PERSON = 100;
const SEARCH_P95_MS = 300;
const PRINT_MS = 20_000;
const PRINT_MEMORY_MB = 300;
// Four in each Family: a birth, a death, a departure and an arrival, so that
// there are as many people as before.
const EVENTS = 200;
const RECAP_MS = 2_000;
const RECAP_READS = 5;
// The smallest book is far larger than a page that says what went wrong.
const BOOK_BYTES = 10_000;

const password = process.env.PRANATA_LOAD_PASSWORD ?? SEED_ADMIN_PASSWORD;
const broken: string[] = [];
const figures: string[] = [];

/** Says a figure now, and again in the block at the end. */
function figure(line: string): void {
	figures.push(line);
	console.log(`load: ${line}`);
}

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
	// Whether a search that finds this many measured what it is for.
	expected: (total: number) => boolean = (total) => total > 0,
): Promise<number[]> {
	const times: number[] = [];
	for (const [n, filter] of filters.entries()) {
		const [time, page] = await timed(() => search(api, filter));
		times.push(time);
		// One that finds nobody would be fast for the wrong reason. The text
		// is not told: it may be a number.
		if (!expected(page.total)) {
			throw new Error(
				`load: search ${n + 1} ${what} found ${page.total} Residents`,
			);
		}
	}
	report(what, times);
	return times;
}

function report(what: string, times: number[]): void {
	const sorted = [...times].sort((a, b) => a - b);
	const at = (share: number) =>
		sorted[Math.ceil(sorted.length * share) - 1] as number;
	const p95 = at(0.95);
	figure(
		`${times.length} searches ${what}: median ${at(0.5).toFixed(0)} ms, p95 ${p95.toFixed(0)} ms, slowest ${at(1).toFixed(0)} ms`,
	);
	if (p95 >= SEARCH_P95_MS) {
		broken.push(`searches ${what}: p95 is ${p95.toFixed(0)} ms`);
	}
}

const seconds = (ms: number) => `${(ms / 1000).toFixed(1)} s`;

/** Times one print, which is a PDF of at least `bytes`. */
async function print(
	api: SeedClient,
	what: string,
	path: string,
	body: unknown,
	bytes: number,
	// Without one it is only told.
	limit?: number,
): Promise<void> {
	const [time, pdf] = await timed(() => api.download(path, body));
	if (new TextDecoder().decode(pdf.slice(0, 5)) !== "%PDF-") {
		throw new Error(`load: ${what} is no PDF`);
	}
	if (pdf.byteLength < bytes) {
		throw new Error(
			`load: ${what} has ${pdf.byteLength} bytes, fewer than ${bytes}`,
		);
	}
	const size = `${(pdf.byteLength / 1024).toFixed(0)} kB`;
	figure(`${what}: ${seconds(time)}, ${size}${limit ? "" : " (no limit)"}`);
	if (limit && time > limit) broken.push(`${what} took ${seconds(time)}`);
}

const list = (
	api: SeedClient,
	what: string,
	filter: ResidentFilter,
	people: number,
) =>
	// Each asks for the numbers, the widest list there is.
	print(
		api,
		`the list of ${what}`,
		getPrintResidentsUrl(),
		{ filter, with_numbers: true },
		people * PDF_BYTES_PER_PERSON,
		PRINT_MS,
	);

/** How far the prints since `before` have raised the API's memory at most. */
function memoryAdded(what: string, before: number): number {
	const peak = memory("VmHWM");
	const added = peak - before;
	figure(
		`the API's memory after ${what}: ${before.toFixed(0)} MB before the prints, ${peak.toFixed(0)} MB at its highest, ${added.toFixed(0)} MB added`,
	);
	return added;
}

/** Families of the Hamlet with two children who can go. */
async function familiesToChange(
	api: SeedClient,
	hamlet_id: string,
	count: number,
): Promise<FamilyDetail[]> {
	const found: FamilyDetail[] = [];
	for (let page = 1; found.length < count; page++) {
		const { families } = await api.post<FamilyPage>(getSearchFamiliesUrl(), {
			filter: { hamlet_id },
			page,
		});
		if (families.length === 0) {
			throw new Error(`load: only ${found.length} Families can change`);
		}
		for (const { id } of families) {
			const family = await api.get<FamilyDetail>(getGetFamilyUrl(id));
			if (childrenOf(family).length >= 2) found.push(family);
		}
	}
	return found.slice(0, count);
}

const childrenOf = ({ members }: FamilyDetail) =>
	members.filter(
		({ relationship, state }) => relationship === "child" && state === "active",
	);

/** One of each event in every Family, one after the other, as staff do it. */
async function recordEvents(
	api: SeedClient,
	families: FamilyDetail[],
	today: string,
): Promise<void> {
	const times: number[] = [];
	for (const family of families) {
		const [first, second] = childrenOf(family);
		if (!first || !second) throw new Error("load: a Family without children");
		const record = async (
			path: string,
			body: (updated_at: string) => object,
		) => {
			const { updated_at } = await api.get<FamilyDetail>(
				getGetFamilyUrl(family.id),
			);
			const input = {
				header: { id: randomUUID(), happened_on: today },
				...body(updated_at),
			};
			const [time] = await timed(() => api.post<ChangeDetail>(path, input));
			times.push(time);
		};
		await record(
			getRecordBirthUrl(),
			(updated_at): Omit<BirthInput, "header"> => ({
				family: family.id,
				updated_at,
				child: {
					name: "Indah Lestari",
					sex: "female",
					relationship: "child",
					birth_place: "Pekanbaru",
					citizenship: "wni",
				},
			}),
		);
		await record(
			getRecordDeathUrl(),
			(updated_at): Omit<DeathInput, "header"> => ({
				resident: first.id,
				updated_at,
				place: "Di rumah",
			}),
		);
		await record(
			getRecordDepartureUrl(),
			(updated_at): Omit<DepartureInput, "header"> => ({
				family: family.id,
				updated_at,
				residents: [second.id],
				to: "Medan",
			}),
		);
		await record(
			getRecordArrivalUrl(),
			(updated_at): Omit<ArrivalInput, "header"> => ({
				from: "Padang",
				family: {
					join: {
						family: family.id,
						updated_at,
						members: [
							{
								name: "Fajar Pratama",
								sex: "male",
								relationship: "relative",
								birth_date: "1995-04-12",
								citizenship: "wni",
							},
						],
					},
				},
			}),
		);
	}
	const sorted = times.sort((a, b) => a - b);
	figure(
		`${sorted.length} events: median ${sorted[sorted.length >> 1]?.toFixed(0)} ms, slowest ${sorted.at(-1)?.toFixed(0)} ms (no limit)`,
	);
}

const peopleIn = (four: Four) =>
	four.wni_l + four.wni_p + four.wna_l + four.wna_p;

/** Times the open month, which is computed from the facts every time. */
async function recap(api: SeedClient, month: string): Promise<void> {
	const times: number[] = [];
	for (let n = 0; n < RECAP_READS; n++) {
		const [time, { total, difference }] = await timed(() =>
			api.get<MonthDetail>(getGetMonthUrl(month)),
		);
		times.push(time);
		const { born, died, arrived, left } = total;
		const events = [born, died, arrived, left].map(peopleIn);
		// A recap that missed them, or does not add up, measured nothing.
		if (difference || events.some((count) => count < EVENTS / 4)) {
			throw new Error(
				`load: the recap has the events ${events.join(", ")} and the difference ${difference}`,
			);
		}
	}
	const slowest = Math.max(...times);
	figure(
		`the recap of the open month with ${EVENTS} events: slowest of ${RECAP_READS} ${slowest.toFixed(0)} ms`,
	);
	if (slowest > RECAP_MS) broken.push(`the recap took ${seconds(slowest)}`);
}

/**
 * The largest print there is, with a second one that waits for its turn. The
 * API lets that wait for 60 s and then answers `print_busy`.
 */
async function largestPrint(
	api: SeedClient,
	month: string,
	people: number,
): Promise<void> {
	const largest = print(
		api,
		"the Resident Register (B.1) of the whole Village",
		getPrintResidentRegisterUrl(),
		{ scope: { kind: "village" } },
		people * PDF_BYTES_PER_PERSON,
	);
	await new Promise((resolve) => setTimeout(resolve, 500));
	const behind = timed(() => api.download(getPrintRecapUrl(month), {})).then(
		([time]) => `came after ${seconds(time)}`,
		(error: Error) => {
			if (!error.message.includes("print_busy")) throw error;
			return "was refused with print_busy";
		},
	);
	const [, outcome] = await Promise.all([largest, behind]);
	figure(`a recap asked for behind it ${outcome} (the queue waits 60 s)`);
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
	figure(`${everyone} Residents, ${progress.families} Families`);
	const inHamlet = (await search(api, { hamlet_id: hamletId })).total;
	if (everyone < RESIDENTS || inHamlet < IN_HAMLET) {
		throw new Error(
			`load: ${everyone} Residents, ${inHamlet} in "${HAMLET}"; the limits are for ${RESIDENTS} and ${IN_HAMLET}`,
		);
	}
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
	if (niks.length !== SEARCHES) {
		throw new Error(`load: ${niks.length} NIKs to look for, not ${SEARCHES}`);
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
			(total) => total === 1,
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

	await lockBaseline(api, password);
	const {
		body: { first_month },
		date,
	} = await api.getWithDate<PopulationStatus>(getGetPopulationStatusUrl());
	if (!first_month) throw new Error("load: the Baseline is not locked");
	const month = first_month.slice(0, 7);
	const changing = await familiesToChange(api, hamletId, EVENTS / 4);
	await recordEvents(api, changing, changeDay(date, first_month));
	await recap(api, month);

	const before = memory("VmRSS");
	await api.post(getConfirmSudoUrl(), { password });
	await list(api, `the Hamlet "${HAMLET}"`, { hamlet_id: hamletId }, inHamlet);
	await list(api, "the whole Village", {}, everyone);
	await print(
		api,
		`the Resident Register (B.1) of the Hamlet "${HAMLET}" with ${inHamlet} people`,
		getPrintResidentRegisterUrl(),
		{ scope: { kind: "hamlet", id: hamletId } },
		inHamlet * PDF_BYTES_PER_PERSON,
		PRINT_MS,
	);
	const added = memoryAdded("these", before);
	if (added > PRINT_MEMORY_MB) {
		broken.push(`the prints added ${added.toFixed(0)} MB`);
	}
	await print(
		api,
		"the Mutation Register (B.2) of the open month",
		getPrintMutationsUrl(month),
		{},
		BOOK_BYTES,
	);
	await print(
		api,
		"the Monthly Recap (B.3) of the open month",
		getPrintRecapUrl(month),
		{},
		BOOK_BYTES,
	);
	await largestPrint(api, month, everyone);
	// The books count against the same limit as the lists before them.
	const inAll = memoryAdded("all of them", before);
	if (inAll > PRINT_MEMORY_MB) {
		broken.push(`all the prints added ${inAll.toFixed(0)} MB`);
	}

	await api.post(getLogoutUrl());
	console.log(["figures:", ...figures.map((line) => `- ${line}`)].join("\n"));
	if (broken.length > 0) {
		throw new Error(`load: over the limit: ${broken.join("; ")}`);
	}
}

await main();
