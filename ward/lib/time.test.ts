// 開発の道具のログのUTC時刻。
import { strictEqual } from "node:assert";
import { test } from "node:test";

import { fileStamp, utcFromSeconds } from "./time.ts";

await test("known instants", () => {
  strictEqual(utcFromSeconds(0), "1970-01-01T00:00:00Z");
  strictEqual(utcFromSeconds(951_782_400), "2000-02-29T00:00:00Z");
  strictEqual(utcFromSeconds(1_700_000_000), "2023-11-14T22:13:20Z");
  strictEqual(utcFromSeconds(1_800_000_000), "2027-01-15T08:00:00Z");
});

await test("the file stamp has no colons", () => {
  const stamp = fileStamp();
  strictEqual(stamp.includes(":"), false);
  strictEqual(stamp.length, "2026-10-21T123456Z".length);
});
