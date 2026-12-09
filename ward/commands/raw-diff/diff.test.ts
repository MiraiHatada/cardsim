// 正規化した版の差分・キーワード・カードの変更の分け方。
import { deepEqual, strictEqual } from "node:assert";
import { test } from "node:test";

import { isRecord } from "../../lib/json.ts";
import {
  JsonObject,
  cardChanges,
  diffEntries,
  entries,
  keywordDelta,
  leadingKeywords,
} from "./diff.ts";
import { compact, entriesJson } from "./report.ts";
import { json, partNames, record } from "./testing.ts";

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
