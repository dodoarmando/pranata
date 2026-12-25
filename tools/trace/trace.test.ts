import { describe, expect, test } from "bun:test";
import { check, report, specsOf, warnings } from "./trace";

const spec = "**D-01 First.** text\n\n**D-02 Second.** text\n";

describe("check", () => {
	test("reports a decision cited nowhere", () => {
		const plan = "### Task 1: Foo\n\n**Decisions:** D-01\n";
		const result = check([spec], [plan], false);
		expect(result.missing).toEqual(["D-02"]);
		expect(result.ok).toBe(false);
	});

	test("accepts roadmap citations in default mode", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01",
			"| Plan | Scope | Decisions |",
			"| --- | --- | --- |",
			"| R1-A Access | Roles | D-02 |",
		].join("\n");
		const result = check([spec], [plan], false);
		expect(result.missing).toEqual([]);
		expect(result.ok).toBe(true);
	});

	test("rejects roadmap-only citations in strict mode", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01",
			"| R1-A Access | Roles | D-02 |",
		].join("\n");
		const result = check([spec], [plan], true);
		expect(result.missing).toEqual(["D-02"]);
		expect(result.ok).toBe(false);
	});

	test("ignores roadmap rows that use the retired Pnn names", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01",
			"| P2 Access | Roles | D-02 |",
		].join("\n");
		const result = check([spec], [plan], false);
		expect(result.missing).toEqual(["D-02"]);
		expect(result.ok).toBe(false);
	});

	test("does not read a release without a plan letter as a roadmap row", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01",
			"| R1 CMS | Content | D-02 |",
		].join("\n");
		expect(check([spec], [plan], false).missing).toEqual(["D-02"]);
	});

	test("accepts Not built citations in both modes", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01",
			"**Not built:** D-02 (non-goal).",
		].join("\n");
		expect(check([spec], [plan], false).ok).toBe(true);
		expect(check([spec], [plan], true).ok).toBe(true);
	});

	test("reports a task heading without a Decisions line", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01, D-02",
			"### Task 3: Foo",
			"Some body.",
			"### Task 4: Bar",
			"**Decisions:** D-01",
		].join("\n");
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual(["Task 3: Foo"]);
		expect(result.ok).toBe(false);
	});

	test("reports unknown ids", () => {
		const plan = "### Task 1: Foo\n**Decisions:** D-01, D-02, D-99\n";
		const result = check([spec], [plan], false);
		expect(result.unknown).toEqual(["D-99"]);
		expect(result.ok).toBe(false);
	});

	test("rejects decision ranges", () => {
		for (const range of [
			"D-01…D-02",
			"D-01...D-02",
			"D-01 - D-02",
			"D-01–D-02",
		]) {
			const plan = `### Task 1: Foo\n**Decisions:** ${range}\n`;
			const result = check([spec], [plan], false);
			expect(result.ranges).toEqual([`Task 1: Foo: ${range}`]);
			expect(result.ok).toBe(false);
		}
		const roadmap =
			"### Task 1: Foo\n**Decisions:** D-01, D-02\n| R1-E Operations | Release | D-01…D-02 |\n";
		const result = check([spec], [roadmap], false);
		expect(result.ranges).toEqual(["roadmap: R1-E Operations"]);
		expect(result.ok).toBe(false);
	});

	test("fails when specs define no decisions", () => {
		const plan = "### Task 1: Foo\n**Decisions:** D-01\n";
		const result = check(["no headings here"], [plan], false);
		expect(result.errors).toEqual(["no decisions found in specs"]);
		expect(result.ok).toBe(false);
	});

	test("fails when plans contain no tasks", () => {
		const result = check([spec], ["nothing"], false);
		expect(result.errors).toContain("no tasks found in plans");
		expect(result.ok).toBe(false);
	});

	test("task heading without a colon still needs decisions", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01",
			"### Task 2 Foo",
		].join("\n");
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual(["Task 2 Foo"]);
		expect(result.ok).toBe(false);
	});

	test("headings inside a fence are not tasks", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01, D-02",
			"```md",
			"### Task 9: Example",
			"```",
		].join("\n");
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual([]);
		expect(result.ok).toBe(true);
	});

	test("decisions inside a fence are not citations", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-02",
			"~~~md",
			"**Decisions:** D-01",
			"~~~",
		].join("\n");
		expect(check([spec], [plan], false).missing).toContain("D-01");
	});

	test("four-digit ids are not read as three-digit ones", () => {
		const longSpec = `${spec}\n**D-123 Third.** text\n`;
		const plan = "### Task 1: Foo\n**Decisions:** D-01, D-02, D-1234\n";
		const result = check([longSpec], [plan], false);
		expect(result.missing).toContain("D-123");
		expect(result.unknown).toContain("D-1234");
	});

	const fenced = (...lines: string[]) =>
		["### Task 1: Foo", "**Decisions:** D-01, D-02", ...lines].join("\n");

	test("unclosed fence warns and swallows the rest", () => {
		const plan = fenced("", "```md", "### Task 2: Hidden");
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual([]);
		expect(result.ok).toBe(true);
		expect(result.unclosedFences).toEqual([
			{ source: "plan", index: 0, line: 4 },
		]);
		expect(warnings(result, ["a-design.md"], ["a-plan.md"])).toEqual([
			"trace: warning: a-plan.md:4: code fence is never closed",
		]);
	});

	test("an unclosed fence in a spec warns too", () => {
		const plan = "### Task 1: Foo\n**Decisions:** D-01, D-02\n";
		const result = check([`${spec}~~~\n`], [plan], false);
		expect(warnings(result, ["a-design.md"], ["a-plan.md"])).toEqual([
			"trace: warning: a-design.md:4: code fence is never closed",
		]);
	});

	test("tildes inside a backtick fence do not close it", () => {
		const plan = fenced("```md", "~~~", "### Task 2: Example", "```");
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual([]);
		expect(result.unclosedFences).toEqual([]);
	});

	test("four-backtick fence holds a three-backtick block", () => {
		const plan = fenced(
			"````md",
			"```ts",
			"```",
			"### Task 2: Example",
			"````",
			"### Task 3: Real",
		);
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual(["Task 3: Real"]);
		expect(result.unclosedFences).toEqual([]);
	});

	test("a longer fence closes, one with an info string does not", () => {
		const plan = fenced(
			"```",
			"```ts",
			"### Task 2: Example",
			"`````  ",
			"### Task 3: Real",
		);
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual(["Task 3: Real"]);
		expect(result.unclosedFences).toEqual([]);
	});

	test("a fence may be indented up to three spaces", () => {
		const plan = fenced("   ```", "### Task 2: Example", "   ```");
		expect(check([spec], [plan], false).tasksWithoutDecisions).toEqual([]);
		const code = fenced("    ```", "### Task 2: Real");
		expect(check([spec], [code], false).tasksWithoutDecisions).toEqual([
			"Task 2: Real",
		]);
	});

	test("backticks in the info string open no fence", () => {
		const plan = fenced("```x``` is inline code", "### Task 2: Real");
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual(["Task 2: Real"]);
		expect(result.unclosedFences).toEqual([]);
	});

	test("fences work with CRLF line endings", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-02",
			"```",
			"**Decisions:** D-01",
			"```",
		].join("\r\n");
		const result = check([spec], [plan], false);
		expect(result.missing).toEqual(["D-01"]);
		expect(result.unclosedFences).toEqual([]);
	});

	test("Task 10 is not read as Task 1", () => {
		const plan = fenced("### Task 10: Bar", "Some body.");
		const result = check([spec], [plan], false);
		expect(result.tasksWithoutDecisions).toEqual(["Task 10: Bar"]);
	});

	test("a roadmap row inside a fence is not a roadmap row", () => {
		const plan = [
			"### Task 1: Foo",
			"**Decisions:** D-01",
			"```",
			"| R1-A Access | Roles | D-02 |",
			"```",
		].join("\n");
		expect(check([spec], [plan], false).missing).toEqual(["D-02"]);
	});
});

describe("strict for one release", () => {
	const r1 = "**D-01 First.** text\n";
	const r2 = "**D-61 Later.** text\n";
	const plan = [
		"### Task 1: Foo",
		"**Decisions:** D-01",
		"| R2-A Server | Volume | D-61 |",
	].join("\n");

	test("a later release's roadmap does not fail the release it judges", () => {
		const result = check([r1, r2], [plan], true, [r1]);
		expect(result.missing).toEqual([]);
		expect(result.unknown).toEqual([]);
		expect(report(result, true, "R1")).toBe("trace (strict, R1): ok");
	});

	test("without a release it judges every spec", () => {
		expect(check([r1, r2], [plan], true).missing).toEqual(["D-61"]);
	});

	test("finds a release's specs by their file name", () => {
		const names = [
			"specs/2026-11-24-pranata-r1-cms-design.md",
			"specs/2026-12-24-anyaman-redesign-design.md",
			"specs/2026-12-25-pranata-r2-population-design.md",
		];
		expect(specsOf("R1", names, ["a", "b", "c"])).toEqual(["a"]);
		expect(specsOf("R9", names, ["a", "b", "c"])).toEqual([]);
	});
});
