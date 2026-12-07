// `ward raw-diff` の版の解決・正規化・差分・報告。外部のプロセスは起こさず、小さなJSONと一時ディレクトリだけを使う。
import { deepEqual, ok, rejects, strictEqual } from "node:assert";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { isRecord } from "../lib/json.ts";
import {
  cardChanges,
  compact,
  diffEntries,
  diffJson,
  entries,
  entriesJson,
  historyFiles,
  htmlUnescape,
  isoUtc,
  JsonObject,
  keywordDelta,
  leadingKeywords,
  newestHistory,
  plainHtml,
  pretty,
  quoted,
  rawDir,
  render,
  resolveVersion,
  run,
  stripTags,
  type Diff,
} from "./raw-diff.ts";

/** テストのJSONを読む。 */
function json(text: string): unknown {
  const value: unknown = JSON.parse(text);
  return value;
}

/** オブジェクトとして読む。 */
function record(value: unknown): Record<string, unknown> {
  if (!isRecord(value)) {
    throw new Error("not an object");
  }
  return value;
}

/** 差分の部分の名前。 */
function partNames(parts: readonly (readonly [string, unknown])[]): readonly string[] {
  return parts.map(([name]) => name);
}

/** 一時ディレクトリを作り、`data/fetched` を用意する。 */
async function testRoot(): Promise<string> {
  const root = await mkdtemp(join(tmpdir(), "raw-diff-"));
  await mkdir(rawDir(root).full, { recursive: true });
  return root;
}

await test("html is flattened", () => {
  strictEqual(
    plainHtml("敵に<br>2ダメージ。<p>次</p><p>次</p>&amp;"),
    "敵に\n2ダメージ。次\n次\n&",
  );
  strictEqual(stripTags("<color=Keyword>守護</color>"), "守護");
});

await test("entities are unescaped and unknown names stay", () => {
  strictEqual(htmlUnescape("&amp;&lt;&gt;&quot;&apos;&nbsp;"), "&<>\"'\u00a0");
  strictEqual(htmlUnescape("&#65;&#x42;&#X43;&#x1F600;"), "ABC😀");
  strictEqual(
    htmlUnescape("&unknown; &#xZZ; &#1114112; &#xD800;"),
    "&unknown; &#xZZ; &#1114112; &#xD800;",
  );
  strictEqual(htmlUnescape("&amp"), "&amp");
});

await test("trimming uses the Unicode White_Space set", () => {
  // U+FEFF（BOM）は White_Space ではないので残り、U+0085（NEL）は White_Space なので落ちる。
  strictEqual(plainHtml("\uFEFF本文\u0085"), "\uFEFF本文");
  deepEqual(leadingKeywords("【守護】\u0085【疾走】"), ["守護", "疾走"]);
  deepEqual(leadingKeywords("【守護】\uFEFF【疾走】"), ["守護"]);
});

await test("br with a White_Space character is a line break", () => {
  strictEqual(plainHtml("A<br\u0085>B"), "A\nB");
  strictEqual(plainHtml("A<br\uFEFF>B"), "AB");
});

await test("keywords keep duplicates and their order", () => {
  deepEqual(keywordDelta(["守護", "守護"], ["守護", "疾走", "疾走"]), ["+疾走", "+疾走", "-守護"]);
  deepEqual(keywordDelta(["守護", "疾走"], ["疾走"]), ["-守護"]);
  deepEqual(keywordDelta([], ["疾走"]), ["+疾走"]);
});

await test("leading keywords stop at the first plain text", () => {
  deepEqual(leadingKeywords("【守護】【疾走】本文<hr>【ファンファーレ】効果"), [
    "守護",
    "疾走",
    "ファンファーレ",
  ]);
  deepEqual(leadingKeywords("【守護】 【疾走】\n本文"), ["守護", "疾走"]);
  deepEqual(leadingKeywords("本文【疾走】"), []);
});

await test("card changes split stats texts qa and other", () => {
  const old = json(
    '{"common":{"name":"A","cost":1,"atk":1,"life":1,"skill_text":"【守護】本文","questions":[1]},"evo":{"skill_text":"旧"},"styles":[]}',
  );
  const updated = json(
    '{"common":{"name":"A","cost":2,"atk":1,"life":1,"skill_text":"【疾走】本文","questions":[]},"evo":{"skill_text":"新"},"styles":[1]}',
  );
  const parts = cardChanges(old, updated);
  deepEqual(partNames(parts), ["stats", "keywords", "texts", "qa", "other"]);
  strictEqual(compact(parts[0]?.[1] ?? null), '{"cost": [1, 2]}');
  strictEqual(compact(parts[1]?.[1] ?? null), '{"common": ["+疾走", "-守護"]}');
  strictEqual(
    compact(parts[2]?.[1] ?? null),
    '{"common": ["【守護】本文", "【疾走】本文"], "evo": ["旧", "新"]}',
  );
  strictEqual(compact(parts[3]?.[1] ?? null), "[[1], []]");
  strictEqual(compact(parts[4]?.[1] ?? null), '["style_card_list"]');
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

await test("faq answers are plain text", () => {
  const data = json(
    '{"contents":[{"id":"a","question":"問","answer":"答<br>2行&amp;","categories":["c"],"revisedAt":"2026-10-19"}]}',
  );
  const map = entries("faq", data);
  strictEqual(record(map.get("a"))["answer"], "答\n2行&");
  strictEqual(
    compact(entriesJson(map)),
    '{"a": {"answer": "答\\n2行&", "categories": ["c"], "question": "問", "revisedAt": "2026-10-19"}}',
  );
});

await test("the structured diff is written with one space of indentation", () => {
  const diff: Diff = {
    kind: "glossary",
    added: new Map(),
    removed: new Map(),
    changed: new Map(),
    old: "2026-10-19T22:41:30.316518+00:00",
    new: "2026-10-19T22:50:21.910492+00:00",
  };
  strictEqual(
    pretty(diffJson(diff), 0),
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

await test("a keyword that appears or disappears is reported beside the text", () => {
  const old = json(
    '{"card_details":{"1":{"common":{"skill_text":"【守護】本文"},"evo":[],"style_card_list":[]}}}',
  );
  const updated = json(
    '{"card_details":{"1":{"common":{"skill_text":"【疾走】本文"},"evo":[],"style_card_list":[]}}}',
  );
  const diff = diffEntries("cards", old, updated);
  strictEqual(
    compact(new JsonObject(diff.changed.get("card 1") ?? [])),
    '{"keywords": {"common": ["+疾走", "-守護"]}, "texts": {"common": ["【守護】本文", "【疾走】本文"]}}',
  );
});

await test("a Q&A change is split from the other fields", () => {
  const old = json(
    '{"card_details":{"1":{"common":{"questions":[{"title":"問"}]},"evo":[],"style_card_list":[]}}}',
  );
  const updated = json(
    '{"card_details":{"1":{"common":{"questions":[]},"evo":[],"style_card_list":[]}}}',
  );
  const diff = diffEntries("cards", old, updated);
  strictEqual(
    compact(new JsonObject(diff.changed.get("card 1") ?? [])),
    '{"qa": [[{"title": "問"}], []]}',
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

await test("the versions resolve by prefix and by path", async () => {
  const root = await testRoot();
  try {
    const raw = rawDir(root);
    await mkdir(join(raw.full, "history"), { recursive: true });
    await writeFile(join(raw.full, "history", "cards-2026-10-15T153102_0000.json"), "{}");
    await writeFile(join(raw.full, "history", "cards-2026-10-19T224130_0000.json"), "{}");
    await writeFile(join(raw.full, "cards.json"), "{}");
    strictEqual(
      (await resolveVersion(root, "cards", "current", raw)).full,
      join(raw.full, "cards.json"),
    );
    strictEqual(
      (await resolveVersion(root, "cards", "2026-10-15", raw)).full,
      join(raw.full, "history", "cards-2026-10-15T153102_0000.json"),
    );
    strictEqual(
      (await resolveVersion(root, "cards", "2026-10-15T153102_0000", raw)).full,
      join(raw.full, "history", "cards-2026-10-15T153102_0000.json"),
    );
    strictEqual(
      (await resolveVersion(root, "cards", join(raw.full, "cards.json"), raw)).full,
      join(raw.full, "cards.json"),
    );
    await rejects(resolveVersion(root, "cards", "2026", raw), {
      message:
        "cards version '2026' matches 2 history files; have: cards-2026-10-15T153102_0000.json, cards-2026-10-19T224130_0000.json",
    });
    await rejects(resolveVersion(root, "faq", "2026-10-15", raw), {
      message: "faq version '2026-10-15' matches 0 history files; have: (none)",
    });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("history lists only the kind's json files", async () => {
  const root = await testRoot();
  try {
    const raw = rawDir(root);
    await mkdir(join(raw.full, "history"), { recursive: true });
    await writeFile(join(raw.full, "history", "cards-2026-10-15T153102_0000.json"), "{}");
    await writeFile(join(raw.full, "history", "cards-2026-10-19T224130_0000.JSON"), "{}");
    await writeFile(join(raw.full, "history", "cards-2026-10-19T224130_0000.txt"), "");
    await writeFile(join(raw.full, "history", "faq-2026-10-19T215202Z.json"), "{}");
    const names = (await historyFiles("cards", raw)).map((file) => file.name);
    deepEqual(names, ["cards-2026-10-15T153102_0000.json", "cards-2026-10-19T224130_0000.JSON"]);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("a kind without history is an error", async () => {
  const root = await testRoot();
  try {
    await writeFile(join(rawDir(root).full, "cards.json"), "{}");
    await rejects(newestHistory("cards", rawDir(root)), { message: "no history for cards" });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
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

await test("faq categories keep an explicit null and default only when missing", () => {
  const map = entries("faq", { contents: [{ id: "a", categories: null }, { id: "b" }] });
  const explicit = map.get("a");
  const missing = map.get("b");
  strictEqual(isRecord(explicit) ? explicit["categories"] : undefined, null);
  deepEqual(isRecord(missing) ? missing["categories"] : undefined, []);
  const diff = diffEntries(
    "faq",
    { contents: [{ id: "a", categories: null }] },
    { contents: [{ id: "a", categories: [] }] },
  );
  strictEqual(diff.changed.size, 1);
});

await test("a sentence is quoted with the other quote mark", () => {
  strictEqual(quoted("2026"), "'2026'");
  strictEqual(quoted("it's"), '"it\'s"');
  strictEqual(quoted('say "hi"'), "'say \"hi\"'");
  strictEqual(quoted("a'b\"c"), "'a\\'b\"c'");
});

await test("a file time is written as UTC to the microsecond", () => {
  strictEqual(isoUtc(0n), "1970-01-01T00:00:00+00:00");
  strictEqual(isoUtc(1_765_000_000_000_000_000n), "2025-12-06T05:46:40+00:00");
  strictEqual(isoUtc(1_765_000_000_123_000_000n), "2025-12-06T05:46:40.123000+00:00");
  strictEqual(isoUtc(1_765_000_000_000_500_000n), "2025-12-06T05:46:40.000500+00:00");
  // マイクロ秒のちょうど半分は偶数の側へ丸める。
  strictEqual(isoUtc(500n), "1970-01-01T00:00:00+00:00");
  strictEqual(isoUtc(1500n), "1970-01-01T00:00:00.000002+00:00");
  strictEqual(isoUtc(1501n), "1970-01-01T00:00:00.000002+00:00");
  // 浮動小数のミリ秒を経ると、端数の0.7マイクロ秒が丸め誤差に埋もれる値。
  strictEqual(isoUtc(1_796_263_384_257_246_700n), "2026-12-03T02:03:04.257247+00:00");
  // 1970年より前の時刻は0として扱う。
  strictEqual(isoUtc(-1_000_000_000n), "1970-01-01T00:00:00+00:00");
});
