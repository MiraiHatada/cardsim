// テストの対象のパスの判定。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { found } from "./testing.ts";

/** `crates/` の外のテストは読まない。 */
await test("a test outside crates is not read", () => {
  const violations = found([
    ["tools/b/tests/common/mod.rs", "pub fn require_catalog() -> u32 { 1 }\n"],
    [
      "tools/b/tests/plain.rs",
      "mod common;\n#[test]\nfn a_test() { common::require_catalog(); }\n",
    ],
    [
      "tools/b/src/lib.rs",
      "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_test() { common::require_db(); }\n}\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** `tests/<name>/main.rs` は `<name>` のテスト。 */
await test("a directory target takes its name", () => {
  const violations = found([
    ["crates/a/tests/game/main.rs", "mod rules;\n"],
    [
      "crates/a/tests/game/rules.rs",
      '#[test]\nfn a_test() { let _ = std::path::Path::new("data/fetched/cards.json"); }\n',
    ],
  ]);
  ok(
    violations.some(
      (line) =>
        line.includes("main.rs:2") &&
        line.includes("`game` reads the data") &&
        line.includes("fetched_game"),
    ),
    violations.join("\n"),
  );
});

/** 対象のディレクトリの名前が接頭辞付きなら通る。 */
await test("a prefixed directory target passes", () => {
  const violations = found([
    ["crates/a/tests/fetched_game/main.rs", "mod rules;\n"],
    [
      "crates/a/tests/fetched_game/rules.rs",
      '#[test]\nfn a_test() { let _ = std::path::Path::new("data/fetched/cards.json"); }\n',
    ],
  ]);
  deepStrictEqual(violations, []);
});
