// 字句と位置の判定（サロゲートペア・識別子の一致）。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { found } from "./testing.ts";

/** コメントのサロゲートペア（絵文字）で、後ろの行と位置がずれない。 */
await test("a surrogate pair in a comment does not shift a data read", () => {
  const emoji = "🙂".repeat(100);
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      `// ${emoji}\n#[test]\nfn a_test() {\n    let _ = "data/fetched/cards.json";\n}\n`,
    ],
  ]);
  ok(
    violations.some((line) => line.includes("plain.rs:4") && line.includes("reads the data")),
    violations.join("\n"),
  );
});

/** 文字列のサロゲートペア（絵文字）で、後ろの行と位置がずれない。 */
await test("a surrogate pair in a string does not shift a data read", () => {
  const emoji = "🙂".repeat(10);
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      `#[test]\nfn a_test() {\n    let _ = "${emoji}";\n    let _ = "data/fetched/cards.json";\n}\n`,
    ],
  ]);
  ok(
    violations.some((line) => line.includes("plain.rs:4") && line.includes("reads the data")),
    violations.join("\n"),
  );
});

/** 文字列にサロゲートペアがあっても共通の関数の本体の終わりまで走査する。 */
await test("a surrogate pair in a common function does not hide the data read", () => {
  const emoji = "🙂".repeat(10);
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      `pub fn load() {\n    let _ = "${emoji}";\n    let _ = std::path::Path::new("data/fetched/cards.json");\n}\n`,
    ],
  ]);
  ok(
    violations.some((line) => line.includes("`load` reads the data")),
    violations.join("\n"),
  );
});

/** `#[cfg(test)]` の前の文字列にサロゲートペアがあっても、テストの区画を読む。 */
await test("a surrogate pair before a source test does not hide the data read", () => {
  const emoji = "🙂".repeat(10);
  const violations = found([
    [
      "crates/b/src/lib.rs",
      `const S: &str = "${emoji}";\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_test() { let _ = "data/fetched/cards.json"; }\n}\n`,
    ],
  ]);
  ok(
    violations.some((line) => line.includes("lib.rs:5") && line.includes("move it")),
    violations.join("\n"),
  );
});

/** 共通関数の直前のコメントにサロゲートペアがあっても、関数内でデータを読む箇所を検出する。 */
await test("a surrogate pair in a common function comment does not hide the data read", () => {
  const emoji = "🙂".repeat(20);
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      `// ${emoji}\npub fn load() {\n    let _ = "data/fetched/cards.json";\n}\n`,
    ],
  ]);
  ok(
    violations.some((line) => line.includes("`load` reads the data")),
    violations.join("\n"),
  );
});

/** サロゲートペアより前の違反も正しい行番号で報告する。 */
await test("a violation before a surrogate pair is still found", () => {
  const emoji = "🙂".repeat(20);
  const violations = found([
    [
      "crates/b/src/lib.rs",
      `#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_test() {\n        let _ = "data/fetched/cards.json";\n        let _ = "${emoji}";\n    }\n}\n`,
    ],
  ]);
  ok(
    violations.some((line) => line.includes("lib.rs:5") && line.includes("move it")),
    violations.join("\n"),
  );
});

/** データを読む関数の名前は識別子の単位で一致する。 */
await test("a function name matches a whole identifier only", () => {
  deepStrictEqual(
    found([["crates/a/tests/plain.rs", "#[test]\nfn a_test() { common::require_dbe(); }\n"]]),
    [],
  );
  deepStrictEqual(
    found([["crates/a/tests/plain.rs", "#[test]\nfn a_test() { common::my_require_db(); }\n"]]),
    [],
  );
  ok(
    found([["crates/a/tests/plain.rs", "#[test]\nfn a_test() { common::require_db(); }\n"]]).some(
      (line) => line.includes("reads the data"),
    ),
  );
});
