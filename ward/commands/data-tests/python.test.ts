// pytest のテストの名前と接頭辞の判定。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { found } from "./testing.ts";

/** Python のテストも接頭辞で見分ける。 */
await test("a python test needs its prefix", () => {
  const violations = found([
    [
      "crates/a/tests/test_plain.py",
      'ROOT = Path(__file__).resolve()\nCARDS = ROOT / "data" / "fetched" / "cards.json"\n',
    ],
  ]);
  ok(
    violations.some((line) => line.includes("test_fetched_plain") && line.includes(":2:")),
    violations.join("\n"),
  );
});

/** 接頭辞の付いた Python のテストは、データを読まなければ落ちる。 */
await test("a python prefix without a data read is reported", () => {
  const violations = found([
    ["crates/a/tests/test_fetched_plain.py", "def test_nothing():\n    assert True\n"],
  ]);
  ok(
    violations.some((line) => line.includes("has a data prefix but reads no data")),
    violations.join("\n"),
  );
});

/** コメントの中のデータのパスは数えない。 */
await test("a data path in a python comment is not a read", () => {
  const violations = found([
    ["crates/a/tests/test_plain.py", '# ROOT / "data" / "fetched" / "cards.json"\n'],
  ]);
  deepStrictEqual(violations, []);
});

/** 本物の `user/` を読む Python のテストは、接頭辞があっても落ちる。 */
await test("a python test that reads the real user place is a violation with any prefix", () => {
  const violations = found([
    ["crates/a/tests/test_captured_plain.py", 'SNAPS = ROOT / "data" / "user" / "eye" / "snaps"\n'],
  ]);
  ok(
    violations.some(
      (line) =>
        line.includes("test_captured_plain.py:1:") &&
        line.includes("reads the real data directory's user/") &&
        line.includes("data/dev/eye/sessions/"),
    ),
    violations.join("\n"),
  );
});

/** ほかのデータを先に読んでいても、後ろの `user/` を見落とさず、その行を言う。 */
await test("a python read of user is found after another data read", () => {
  const violations = found([
    [
      "crates/a/tests/test_captured_plain.py",
      'CARDS = ROOT / "data" / "fetched" / "cards.json"\n' +
        'SNAPS = ROOT / "data" / "user" / "eye" / "snaps"\n',
    ],
  ]);
  ok(
    violations.some((line) => line.includes("test_captured_plain.py:2:") && line.includes("user/")),
    violations.join("\n"),
  );
});
