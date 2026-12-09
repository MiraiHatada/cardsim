// 版の解決・history の一覧・取得日時の書き方。
import { deepEqual, rejects, strictEqual } from "node:assert";
import { mkdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { newestHistory } from "./raw-diff.ts";
import { testRoot } from "./testing.ts";
import { historyFiles, isoUtc, rawDir, resolveVersion } from "./versions.ts";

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
