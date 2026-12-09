// `ward raw-diff` の版の解決・正規化・差分・報告。外部のプロセスは起こさず、小さなJSONと一時ディレクトリだけを使う。
import { deepEqual, ok, strictEqual } from "node:assert";
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { diffEntries, entries } from "./diff.ts";
import { run } from "./raw-diff.ts";
import { render } from "./report.ts";
import { json, testRoot } from "./testing.ts";
import { rawDir } from "./versions.ts";

await test("stats and other changes are one line per field", () => {
  const old = json(
    '{"card_details":{"1":{"common":{"name":"A","cost":1,"atk":1,"foo":"x","bar":"y"},"evo":{},"style_card_list":[]}}}',
  );
  const updated = json(
    '{"card_details":{"1":{"common":{"name":"A","cost":2,"atk":3,"foo":"z","bar":"w"},"evo":{},"style_card_list":[]}}}',
  );
  const diff = diffEntries("cards", old, updated);
  const text = render(diff, "A", "B", entries("cards", updated));
  strictEqual(
    text,
    "== cards: A -> B ==\n\
added 0 / removed 0 / changed 1\n\
[changed] card 1 A\n\
  stats cost: 1 -> 2\n\
  stats atk: 1 -> 3\n\
  other common.bar\n\
  other common.foo\n",
  );
  ok(!text.includes("  stats:"), text);
  ok(!text.includes("  other:"), text);
});

await test("a list diff reports added removed and changed", () => {
  const old = json('{"glossary_list":[{"title":"語","text":"前"},{"title":"消える","text":"x"}]}');
  const updated = json(
    '{"glossary_list":[{"title":"語","text":"後"},{"title":"増える","text":"y"}]}',
  );
  const diff = diffEntries("glossary", old, updated);
  strictEqual(diff.added.size, 1);
  strictEqual(diff.removed.size, 1);
  strictEqual(diff.changed.size, 1);
  strictEqual(
    render(diff, "前の版", "後の版", entries("glossary", updated)),
    "== glossary: 前の版 -> 後の版 ==\n\
added 1 / removed 1 / changed 1\n\
[added] 増える\n\
[removed] 消える\n\
[changed] 語\n\
  text before: 前\n\
  text after: 後\n",
  );
});

await test("forms are added and removed as their own keys", () => {
  const old = json(
    '{"card_details":{"1":{"common":{},"evo":[],"style_card_list":[]}},"specific_effect_card_info":{"12":{"specific_effect_type":1}}}',
  );
  const updated = json(
    '{"card_details":{"1":{"common":{},"evo":[],"style_card_list":[]}},"specific_effect_card_info":{"14":{"specific_effect_type":2,"cost":0}}}',
  );
  const diff = diffEntries("cards", old, updated);
  deepEqual([...diff.added.keys()], ["form 14"]);
  deepEqual([...diff.removed.keys()], ["form 12"]);
  strictEqual(
    render(diff, "A", "B", entries("cards", updated)),
    "== cards: A -> B ==\nadded 1 / removed 1 / changed 0\n[added] form 14 (type 2)\n[removed] form 12 (type 1)\n",
  );
});

await test("a broken JSON exits with 1 and one line", async () => {
  const root = await testRoot();
  const messages: string[] = [];
  const original = console.error;
  try {
    const raw = rawDir(root);
    await mkdir(join(raw.full, "history"), { recursive: true });
    await writeFile(join(raw.full, "history", "cards-2026-01-01T000000_0000.json"), "{}");
    await writeFile(join(raw.full, "cards.json"), '{\n "a": 1,\n "b": x\n}');
    console.error = (message?: unknown) => {
      messages.push(String(message));
    };
    strictEqual(await run(root, ["diff", "cards"]), 1);
  } finally {
    console.error = original;
    await rm(root, { recursive: true, force: true });
  }
  strictEqual(messages.length, 1);
  const message = messages[0] ?? "";
  ok(!message.includes("\n"), message);
  ok(message.includes("invalid JSON"), message);
  ok(message.startsWith(`cannot read ${join("data", "fetched", "cards.json")}: `), message);
});

await test("a relative json path is written from the root with LF", async (context) => {
  const root = await testRoot();
  context.mock.method(process.stdout, "write", () => true);
  try {
    const raw = rawDir(root);
    await mkdir(join(raw.full, "history"), { recursive: true });
    await writeFile(
      join(raw.full, "history", "cards-2026-01-01T000000_0000.json"),
      '{"fetched_at": "old", "card_details": {}}',
    );
    await writeFile(
      join(raw.full, "cards.json"),
      '{"fetched_at": "new", "card_details": {"1": {"common": {"name": "x"}}}}',
    );
    strictEqual(await run(root, ["diff", "cards", "--json", join("out", "report.json")]), 0);
    const text = await readFile(join(root, "out", "report.json"), "utf8");
    ok(!text.includes("\r"), text);
    ok(text.includes('"card 1"'), text);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("a file that is not UTF-8 exits with 1", async (context) => {
  const root = await testRoot();
  const error = context.mock.method(console, "error", () => undefined);
  try {
    const raw = rawDir(root);
    await mkdir(join(raw.full, "history"), { recursive: true });
    await writeFile(join(raw.full, "history", "glossary-2026-01-01T000000_0000.json"), "{}");
    await writeFile(
      join(raw.full, "glossary.json"),
      new Uint8Array([0x7b, 0x22, 0x61, 0x22, 0x3a, 0x22, 0xff, 0x22, 0x7d]),
    );
    strictEqual(await run(root, ["diff", "glossary"]), 1);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
  strictEqual(error.mock.callCount(), 1);
  const message = String(error.mock.calls[0]?.arguments[0]);
  ok(message.startsWith(`cannot read ${join("data", "fetched", "glossary.json")}: `), message);
});

await test("a bad argument or an unknown kind exits with 2", async (context) => {
  const root = await testRoot();
  context.mock.method(console, "error", () => undefined);
  try {
    strictEqual(await run(root, ["diff", "decks"]), 2);
    strictEqual(await run(root, ["diff"]), 2);
    strictEqual(await run(root, ["diff", "cards", "--json"]), 2);
    strictEqual(await run(root, ["diff", "cards", "a", "b", "c"]), 2);
    strictEqual(await run(root, ["list", "decks"]), 2);
    strictEqual(await run(root, ["list", "--history"]), 2);
    strictEqual(await run(root, ["show"]), 2);
    strictEqual(await run(root, []), 2);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("argument errors print only the message", async () => {
  const root = await testRoot();
  const messages: string[] = [];
  const original = console.error;
  try {
    console.error = (message?: unknown) => {
      messages.push(String(message));
    };
    strictEqual(await run(root, ["diff"]), 2);
    strictEqual(await run(root, ["diff", "cards", "a", "b", "c"]), 2);
    strictEqual(await run(root, ["diff", "decks"]), 2);
    strictEqual(await run(root, ["list", "decks"]), 2);
    strictEqual(await run(root, ["show"]), 2);
    strictEqual(await run(root, []), 2);
  } finally {
    console.error = original;
    await rm(root, { recursive: true, force: true });
  }
  deepEqual(messages, [
    "a kind is required",
    "unexpected argument: c",
    "unknown kind: decks",
    "unknown kind: decks",
    "unknown raw-diff command: show",
    "a subcommand is required: list or diff",
  ]);
});
