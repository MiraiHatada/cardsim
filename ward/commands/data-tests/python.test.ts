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
