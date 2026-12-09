// 差分のJSON・値の書き方・引用符。
import { strictEqual } from "node:assert";
import { test } from "node:test";

import { type Diff } from "./diff.ts";
import { diffJson, displayValue, pretty, quoted } from "./report.ts";

await test("the structured diff is written with two spaces of indentation", () => {
  const diff: Diff = {
    kind: "glossary",
    added: new Map(),
    removed: new Map(),
    changed: new Map(),
    old: "2026-10-19T22:41:30.316518+00:00",
    new: "2026-10-19T22:50:21.910492+00:00",
  };
  strictEqual(
    pretty(diffJson(diff)),
    '{\n\
  "kind": "glossary",\n\
  "added": {},\n\
  "removed": {},\n\
  "changed": {},\n\
  "old": "2026-10-19T22:41:30.316518+00:00",\n\
  "new": "2026-10-19T22:50:21.910492+00:00"\n\
}',
  );
});

await test("values are written with the json spelling", () => {
  strictEqual(displayValue(null), "null");
  strictEqual(displayValue(true), "true");
  strictEqual(displayValue(false), "false");
  strictEqual(displayValue("text"), '"text"');
  strictEqual(displayValue(2), "2");
  strictEqual(displayValue([1, 2]), "[1, 2]");
});

await test("a sentence is quoted with the other quote mark", () => {
  strictEqual(quoted("2026"), "'2026'");
  strictEqual(quoted("it's"), '"it\'s"');
  strictEqual(quoted('say "hi"'), "'say \"hi\"'");
  strictEqual(quoted("a'b\"c"), "'a\\'b\"c'");
});
