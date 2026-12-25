import { readdirSync, readFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";

const ID = /\bD-\d+\b/g;
const DEFINITION = /^\*\*(D-\d+) /;
const DECISIONS_PREFIX = "**Decisions:**";
const NOT_BUILT_PREFIX = "**Not built:**";

export type TraceResult = {
	ok: boolean;
	missing: string[];
	tasksWithoutDecisions: string[];
	unknown: string[];
	ranges: string[];
	errors: string[];
	// Warnings only: they do not change `ok` or the exit code.
	unclosedFences: UnclosedFence[];
};

export type UnclosedFence = {
	source: "spec" | "plan";
	index: number;
	line: number;
};

// CommonMark fences: up to three spaces, then three or more backticks or tildes.
const FENCE = /^ {0,3}(`{3,}|~{3,})(.*)$/;

const RANGE = /…|\.{3}|D-\d+\s*[–—-]\s*D-\d+/;

function ids(text: string): string[] {
	return text.match(ID) ?? [];
}

// The line that opened the fence still open at the end of the text, if any.
// Calls `visit` for every line outside a fence.
function scan(
	text: string,
	visit: (line: string) => void = () => {},
): number | undefined {
	let open: { marker: string; line: number } | undefined;
	for (const [index, line] of text.split(/\r?\n/).entries()) {
		const [, marker, rest = ""] = FENCE.exec(line) ?? [];
		if (open !== undefined) {
			// Same character, at least as long, and no info string.
			if (marker?.startsWith(open.marker) && rest.trim() === "") {
				open = undefined;
			}
		} else if (
			marker !== undefined &&
			// A backtick fence's info string cannot contain a backtick.
			!(marker.startsWith("`") && rest.includes("`"))
		) {
			open = { marker, line: index + 1 };
		} else {
			visit(line);
		}
	}
	return open?.line;
}

function unclosed(
	source: UnclosedFence["source"],
	texts: string[],
): UnclosedFence[] {
	return texts.flatMap((text, index) => {
		const line = scan(text);
		return line === undefined ? [] : [{ source, index, line }];
	});
}

function defined(specs: string[]): Set<string> {
	const found = new Set<string>();
	for (const spec of specs) {
		for (const line of spec.split("\n")) {
			const match = DEFINITION.exec(line);
			if (match?.[1]) found.add(match[1]);
		}
	}
	return found;
}

type Citations = {
	task: Set<string>;
	notBuilt: Set<string>;
	roadmap: Set<string>;
	tasksWithoutDecisions: string[];
	taskCount: number;
	ranges: string[];
};

function cite(plans: string[]): Citations {
	const result: Citations = {
		task: new Set(),
		notBuilt: new Set(),
		roadmap: new Set(),
		tasksWithoutDecisions: [],
		taskCount: 0,
		ranges: [],
	};
	for (const plan of plans) {
		let pending: string | undefined;
		let current = "no task";
		const closeTask = () => {
			if (pending !== undefined) result.tasksWithoutDecisions.push(pending);
			pending = undefined;
		};
		scan(plan, (line) => {
			if (line.startsWith("### ")) {
				closeTask();
				const heading = /^### (Task \d+(?::.*| .*)?)$/.exec(line);
				if (heading?.[1]) {
					pending = heading[1].trim();
					current = pending;
					result.taskCount++;
				}
			} else if (line.startsWith(DECISIONS_PREFIX)) {
				if (RANGE.test(line)) {
					result.ranges.push(
						`${current}: ${line.slice(DECISIONS_PREFIX.length).trim()}`,
					);
				}
				for (const id of ids(line)) result.task.add(id);
				pending = undefined;
			} else if (line.startsWith(NOT_BUILT_PREFIX)) {
				if (RANGE.test(line)) {
					result.ranges.push(
						`Not built: ${line.slice(NOT_BUILT_PREFIX.length).trim()}`,
					);
				}
				for (const id of ids(line)) result.notBuilt.add(id);
			} else if (/^\|\s*R\d+-[A-Z]\b/.test(line)) {
				const cells = line.split("|").slice(1, -1);
				const last = cells.at(-1) ?? "";
				if (RANGE.test(last)) {
					result.ranges.push(`roadmap: ${(cells[0] ?? "").trim()}`);
				}
				for (const id of ids(last)) result.roadmap.add(id);
			}
		});
		closeTask();
	}
	return result;
}

// A release's specs carry its name in their file name: `…-r1-…-design.md`.
export function specsOf(
	release: string,
	names: string[],
	texts: string[],
): string[] {
	const tag = `-${release.toLowerCase()}-`;
	return texts.filter((_, index) => basename(names[index] ?? "").includes(tag));
}

// `judged` are the specs whose decisions must be cited; citations of any
// decision in `specs` are known.
export function check(
	specs: string[],
	plans: string[],
	strict: boolean,
	judged: string[] = specs,
): TraceResult {
	const known = defined(specs);
	const cited = cite(plans);
	const accepted = new Set([...cited.task, ...cited.notBuilt]);
	if (!strict) for (const id of cited.roadmap) accepted.add(id);

	const all = new Set([...cited.task, ...cited.notBuilt, ...cited.roadmap]);
	const missing = [...defined(judged)].filter((id) => !accepted.has(id)).sort();
	const unknown = [...all].filter((id) => !known.has(id)).sort();
	const tasksWithoutDecisions = cited.tasksWithoutDecisions;
	const errors: string[] = [];
	if (known.size === 0) errors.push("no decisions found in specs");
	if (cited.taskCount === 0) errors.push("no tasks found in plans");
	return {
		ok:
			missing.length === 0 &&
			unknown.length === 0 &&
			tasksWithoutDecisions.length === 0 &&
			cited.ranges.length === 0 &&
			errors.length === 0,
		missing,
		tasksWithoutDecisions,
		unknown,
		ranges: cited.ranges,
		errors,
		unclosedFences: [...unclosed("spec", specs), ...unclosed("plan", plans)],
	};
}

function readMarkdown(dir: string): { names: string[]; texts: string[] } {
	const names = readdirSync(dir)
		.filter((name) => name.endsWith(".md"))
		.sort()
		.map((name) => join(dir, name));
	return { names, texts: names.map((name) => readFileSync(name, "utf8")) };
}

export function warnings(
	result: TraceResult,
	specNames: string[],
	planNames: string[],
): string[] {
	return result.unclosedFences.map(({ source, index, line }) => {
		const names = source === "spec" ? specNames : planNames;
		return `trace: warning: ${names[index]}:${line}: code fence is never closed`;
	});
}

export function report(
	result: TraceResult,
	strict: boolean,
	release?: string,
): string {
	const base = strict ? "strict" : "default";
	const mode = release === undefined ? base : `${base}, ${release}`;
	if (result.ok) return `trace (${mode}): ok`;
	const lines = [`trace (${mode}): FAILED`];
	for (const error of result.errors) lines.push(`Error: ${error}`);
	if (result.ranges.length > 0) {
		lines.push("Ranges are not allowed, list each ID individually:");
		for (const range of result.ranges) lines.push(`  - ${range}`);
	}
	if (result.missing.length > 0) {
		lines.push(
			`Decisions not cited by any plan task: ${result.missing.join(", ")}`,
		);
	}
	if (result.tasksWithoutDecisions.length > 0) {
		lines.push("Tasks without a Decisions line:");
		for (const task of result.tasksWithoutDecisions) lines.push(`  - ${task}`);
	}
	if (result.unknown.length > 0) {
		lines.push(
			`Cited but not defined in any spec: ${result.unknown.join(", ")}`,
		);
	}
	return lines.join("\n");
}

if (import.meta.main) {
	const flag = process.argv.indexOf("--strict");
	const strict = flag !== -1;
	const release = strict ? process.argv[flag + 1] : undefined;
	const root = resolve(import.meta.dir, "../..");
	let specs: ReturnType<typeof readMarkdown>;
	let plans: ReturnType<typeof readMarkdown>;
	try {
		specs = readMarkdown(join(root, "docs/superpowers/specs"));
		plans = readMarkdown(join(root, "docs/superpowers/plans"));
	} catch (error) {
		const reason = error instanceof Error ? error.message : String(error);
		console.error(`trace: cannot read docs directories: ${reason}`);
		process.exit(1);
	}
	let judged = specs.texts;
	if (release !== undefined) {
		judged = specsOf(release, specs.names, specs.texts);
		if (judged.length === 0) {
			console.error(`trace: no spec for release ${release}`);
			process.exit(1);
		}
	}
	const result = check(specs.texts, plans.texts, strict, judged);
	for (const warning of warnings(result, specs.names, plans.names)) {
		console.error(warning);
	}
	console.log(report(result, strict, release));
	process.exit(result.ok ? 0 : 1);
}
