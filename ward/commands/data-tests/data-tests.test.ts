// `ward data-tests` の判定。外部のプロセスは起こさず、ファイルの一覧と中身を渡して確かめる。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { writeReport } from "./data-tests.ts";
import { found } from "./testing.ts";

/** 接頭辞の無いテストがデータを読めば落ちる。 */
await test("an unmarked test that reads the data is reported", () => {
  const violations = found([
    ["crates/a/tests/common/mod.rs", "pub fn require_catalog() -> u32 { 1 }\n"],
    [
      "crates/a/tests/plain.rs",
      "mod common;\n#[test]\nfn a_test() { common::require_catalog(); }\n",
    ],
  ]);
  ok(
    violations.some(
      (line) =>
        line.includes("plain.rs") &&
        line.includes("reads the data") &&
        line.includes("fetched_plain"),
    ),
    violations.join("\n"),
  );
});

/** 接頭辞を付けたのにデータを読まなければ落ちる。 */
await test("a prefix without a data read is reported", () => {
  const violations = found([["crates/a/tests/fetched_plain.rs", "#[test]\nfn a_test() {}\n"]]);
  ok(
    violations.some((line) => line.includes("reads no data")),
    violations.join("\n"),
  );
});

/** コメントの中の関数の名前は数えない。 */
await test("a function name in a comment does not mark a file", () => {
  const violations = found([
    ["crates/a/tests/plain.rs", "// common::require_catalog()\n#[test]\nfn a_test() {}\n"],
  ]);
  deepStrictEqual(violations, []);
});

/** コメントの中のパスは数えない（接頭辞なしは通り、接頭辞ありは付け過ぎで落ちる）。 */
await test("comments are not data reads", () => {
  const comment = '// Path::new("data").join("fetched")\n#[test]\nfn a_test() {}\n';
  deepStrictEqual(found([["crates/a/tests/plain.rs", comment]]), []);
  const violations = found([["crates/a/tests/fetched_plain.rs", comment]]);
  ok(
    violations.some((line) => line.includes("reads no data")),
    violations.join("\n"),
  );
});

/** 使う人だけが組む `-lab` の crate は見ない。 */
await test("a lab crate is not checked", () => {
  const source = "#[test]\nfn a_test() { common::require_catalog(); }\n";
  deepStrictEqual(found([["crates/a-lab/tests/plain.rs", source]]), []);
  ok(found([["crates/a/tests/plain.rs", source]]).length > 0);
});

/** raw 文字列も文字列として見る。 */
await test("raw strings are strings", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        '    let _ = std::path::Path::new(r"data").join(r"fetched");\n' +
        '    let _ = r#"data/fetched/cards.json"#;\n' +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("plain.rs") && line.includes("reads the data")),
    violations.join("\n"),
  );
});

/** `#[cfg(test)]` より前の本体が定数を使うだけなら、テストのデータ読みではない。 */
await test("a source body using a constant is not a test read", () => {
  const violations = found([
    [
      "crates/a/src/main.rs",
      'const DATA: &str = "data/fetched/cards.json";\n' +
        "fn main() { let _ = DATA; }\n" +
        "#[cfg(test)]\n" +
        "mod tests {\n" +
        "    #[test]\n" +
        "    fn a_test() { assert_eq!(1 + 1, 2); }\n" +
        "}\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** 集計の行と終了コードは、違反の有無で変わる。 */
await test("the report ends with one summary line", () => {
  const empty = writeReport([]);
  deepStrictEqual(empty, {
    code: 0,
    text: "every test that reads the data has a fetched_ or captured_ prefix",
  });
  const violation = {
    path: "crates/a/tests/plain.rs",
    line: 3,
    message: "the test `a_test` reads the data",
  };
  deepStrictEqual(writeReport([violation]), {
    code: 1,
    text:
      "crates/a/tests/plain.rs:3: the test `a_test` reads the data\n" +
      "1 test file(s) have the wrong data prefix",
  });
});
