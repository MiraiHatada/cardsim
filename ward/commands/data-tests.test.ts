// `ward data-tests` の判定。外部のプロセスは起こさず、ファイルの一覧と中身を渡して確かめる。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { check, formatViolation, writeReport } from "./data-tests.ts";

/** パスと中身の組を検査し、違反を1行ずつ返す。 */
function found(files: readonly (readonly [string, string])[]): readonly string[] {
  return check(files.map(([path, source]) => ({ path, source }))).map(formatViolation);
}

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

/** コメントと `#[ignore]` のテストは数えない。 */
await test("comments and ignored tests do not mark a file", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      "// common::require_catalog()\n" +
        "#[test]\n" +
        "fn a_test() {}\n" +
        '#[ignore = "reads the data"]\n' +
        "#[test]\n" +
        "fn a_slow_test() { common::require_catalog(); }\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** `#[cfg(test)]` の中のデータ読みは、移すまで落ちる。 */
await test("a data read in a source test is reported", () => {
  const violations = found([
    [
      "crates/a/src/lib.rs",
      "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_test() { common::require_db(); }\n}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("lib.rs:4") && line.includes("move it")),
    violations.join("\n"),
  );
});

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

/** `#[cfg(test)] use` の後ろのテストでないコードは、テストとして見ない。 */
await test("code after a test only use is not a test", () => {
  const violations = found([
    [
      "crates/b/src/lib.rs",
      "#[cfg(test)]\n" +
        "use std::path::Path;\n" +
        'pub fn real() -> &\'static str { "data/fetched/cards.json" }\n' +
        "#[cfg(test)]\n" +
        "mod tests {}\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** `internal/` は公開版に入らないので読まない。 */
await test("a test under internal is not read", () => {
  const violations = found([
    ["internal/b/tests/common/mod.rs", "pub fn require_catalog() -> u32 { 1 }\n"],
    [
      "internal/b/tests/plain.rs",
      "mod common;\n#[test]\nfn a_test() { common::require_catalog(); }\n",
    ],
    [
      "internal/b/src/lib.rs",
      "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_test() { common::require_db(); }\n}\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** 共通の関数を一覧に足し忘れると落ちる。 */
await test("a common function that reads the data must be listed", () => {
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      'pub fn load() -> u32 { let _ = std::path::Path::new("data/fetched/cards.json"); 1 }\n',
    ],
  ]);
  ok(
    violations.some((line) => line.includes("`load` reads the data")),
    violations.join("\n"),
  );
});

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

/** `data_dirs()` から撮影の場所を引くテストは `captured_` を求める。 */
await test("a captured place needs the captured prefix", () => {
  const violations = found([
    [
      "crates/a/tests/fetched_probe.rs",
      "#[test]\nfn a_test() {\n    let _ = data_dirs().eye_sessions();\n}\n",
    ],
  ]);
  ok(
    violations.some(
      (line) => line.includes("reads the captured data") && line.includes("captured_"),
    ),
    violations.join("\n"),
  );
});

/** `data_dirs()` から取得の場所を引くテストは `fetched_` を求める。 */
await test("a fetched place needs the fetched prefix", () => {
  const violations = found([
    [
      "crates/a/tests/captured_probe.rs",
      "#[test]\nfn a_test() {\n    let _ = data_dirs().cards_json(DataLang::Ja);\n}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("reads the fetched data") && line.includes("fetched_")),
    violations.join("\n"),
  );
});

/** 撮影の場所を引く `captured_` のテストは通る。 */
await test("a captured place passes with the captured prefix", () => {
  const violations = found([
    [
      "crates/a/tests/captured_probe.rs",
      "#[test]\nfn a_test() {\n    let _ = data_dirs().dev_eye_cases();\n}\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** `#[ignore]` のテストが引く `data_dirs()` の場所は数えない。 */
await test("an ignored test does not mark a data_dirs place", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      '#[ignore = "slow"]\n' +
        "#[test]\n" +
        "fn a_slow_test() {\n" +
        "    let _ = data_dirs().cards_json(DataLang::Ja);\n" +
        "}\n",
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

/** 分けて組み立てたパスでも、接頭辞の無いテストを落とす。 */
await test("a split data path is reported", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        '    let _ = std::path::Path::new("data").join("fetched").join("cards.json");\n' +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("plain.rs:3") && line.includes("reads the data")),
    violations.join("\n"),
  );
});

/** `#[ignore]` のテストの組み立ての後ろにある、普通のテストの組み立ても落ちる。 */
await test("a split data path after an ignored test is reported", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      '#[ignore = "slow"]\n' +
        "#[test]\n" +
        "fn a_slow_test() {\n" +
        '    let _ = std::path::Path::new("data").join("fetched");\n' +
        "}\n" +
        "#[test]\n" +
        "fn a_test() {\n" +
        '    let _ = std::path::Path::new("data").join("fetched").join("cards.json");\n' +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("plain.rs:8") && line.includes("reads the data")),
    violations.join("\n"),
  );
});

/** 分けて組み立てたパスを読む共通の関数も、一覧に無ければ落ちる。 */
await test("a split data path in a common function is reported", () => {
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      "pub fn load() -> std::path::PathBuf {\n" +
        '    std::path::Path::new("data").join("fetched").join("cards.json")\n' +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("`load` reads the data")),
    violations.join("\n"),
  );
});

/** `"data"` がJSONのキーでも、パスの組み立てでなければ数えない。 */
await test("json keys named data are not a path", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        '    let value = serde_json::json!({ "data": { "raw": true } });\n' +
        '    let _ = std::path::Path::new("tmp").join("raw");\n' +
        "    let _ = value;\n" +
        "}\n",
    ],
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

/** モジュールの段の定数にデータのパスがあれば、その名前を使う関数も落ちる。 */
await test("a module constant marks the functions that use it", () => {
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      'const DATA: &str = "data/fetched/cards.json";\n' +
        "pub fn load() -> std::path::PathBuf { std::path::PathBuf::from(DATA) }\n" +
        "pub fn unrelated() -> u32 { 1 }\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("`load` reads the data")),
    violations.join("\n"),
  );
  ok(!violations.some((line) => line.includes("`unrelated`")), violations.join("\n"));
});

/** ほかのファイルの定数を使うテストも、データを読む。 */
await test("a constant in a common file marks a test that uses it", () => {
  const constants = [
    "crates/a/tests/common/mod.rs",
    'pub const DATA: &str = "data/fetched/cards.json";\n',
  ] as const;
  const plain = [
    "crates/a/tests/plain.rs",
    "mod common;\n#[test]\nfn a_test() { let _ = common::DATA; }\n",
  ] as const;
  const violations = found([constants, plain]);
  ok(
    violations.some((line) => line.includes("plain.rs:3") && line.includes("reads the data")),
    violations.join("\n"),
  );
  const prefixed = [
    "crates/a/tests/fetched_plain.rs",
    "mod common;\n#[test]\nfn a_test() { let _ = common::DATA; }\n",
  ] as const;
  deepStrictEqual(found([constants, prefixed]), []);
});

/** 定数が別の定数を引くだけなら、2段はたどらない。 */
await test("a constant that only refers to another constant is not followed", () => {
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      'pub const DATA: &str = "data/fetched/cards.json";\npub const ALIAS: &str = DATA;\n',
    ],
    ["crates/a/tests/plain.rs", "#[test]\nfn a_test() { let _ = common::ALIAS; }\n"],
  ]);
  deepStrictEqual(
    violations.filter((line) => line.includes("plain.rs")),
    [],
  );
});

/** 入れ子の `mod` の定数も見る。 */
await test("a constant in a nested module is found", () => {
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      'pub mod inner { pub const DATA: &str = "data/fetched/cards.json"; }\n',
    ],
    [
      "crates/a/tests/plain.rs",
      "mod common;\n#[test]\nfn a_test() { let _ = common::inner::DATA; }\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("plain.rs:3") && line.includes("reads the data")),
    violations.join("\n"),
  );
});

/** 定数と、それを使う関数が別のファイルでも、関数をデータを読むと見る。 */
await test("a constant marks a function in another common file", () => {
  const violations = found([
    ["crates/a/tests/common/data.rs", 'pub const DATA: &str = "data/fetched/cards.json";\n'],
    [
      "crates/a/tests/common/mod.rs",
      "pub mod data;\npub fn load() -> &'static str { data::DATA }\n",
    ],
  ]);
  ok(
    violations.some(
      (line) => line.includes("common/mod.rs") && line.includes("`load` reads the data"),
    ),
    violations.join("\n"),
  );
});

/** `src/` の定数を同じパッケージの `src/` の `#[cfg(test)]` が引くと落ちる。 */
await test("a source constant used in a source test is reported", () => {
  const violations = found([
    [
      "crates/a/src/lib.rs",
      'const DATA: &str = "data/fetched/cards.json";\n' +
        "#[cfg(test)]\n" +
        "mod tests {\n" +
        "    #[test]\n" +
        "    fn a_test() { let _ = DATA; }\n" +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("lib.rs:5") && line.includes("move it")),
    violations.join("\n"),
  );
});

/** `src/` の別のファイルの定数を `crate::paths::DATA` のように引いても落ちる。 */
await test("a source constant in another file used in a source test is reported", () => {
  const violations = found([
    ["crates/a/src/paths.rs", 'pub const DATA: &str = "data/fetched/cards.json";\n'],
    [
      "crates/a/src/lib.rs",
      "#[cfg(test)]\n" +
        "mod tests {\n" +
        "    #[test]\n" +
        "    fn a_test() { let _ = crate::paths::DATA; }\n" +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("lib.rs:4") && line.includes("move it")),
    violations.join("\n"),
  );
});

/** `src/` の `pub` の定数を `tests/` が引くなら、そのテストにも接頭辞が要る。 */
await test("a library constant used in a test needs the prefix", () => {
  const library = [
    "crates/a/src/lib.rs",
    'pub const DATA: &str = "data/fetched/cards.json";\n',
  ] as const;
  const plain = [
    "crates/a/tests/plain.rs",
    "#[test]\nfn a_test() { let _ = my_crate::DATA; }\n",
  ] as const;
  const violations = found([library, plain]);
  ok(
    violations.some((line) => line.includes("plain.rs") && line.includes("reads the data")),
    violations.join("\n"),
  );
  const prefixed = [
    "crates/a/tests/fetched_plain.rs",
    "#[test]\nfn a_test() { let _ = my_crate::DATA; }\n",
  ] as const;
  deepStrictEqual(found([library, prefixed]), []);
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

/** 別のパッケージの `src/` の定数は、そのパッケージの表に入らない。 */
await test("a constant of another package is not in the table", () => {
  const violations = found([
    ["crates/a/src/lib.rs", 'pub const DATA: &str = "data/fetched/cards.json";\n'],
    ["crates/b/tests/plain.rs", "#[test]\nfn a_test() { let _ = a::DATA; }\n"],
  ]);
  deepStrictEqual(violations, []);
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
