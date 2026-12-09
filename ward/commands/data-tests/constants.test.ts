// データのパスを持つ定数と、テストの区画の判定。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { found } from "./testing.ts";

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

/** 別のパッケージの `src/` の定数は、そのパッケージの表に入らない。 */
await test("a constant of another package is not in the table", () => {
  const violations = found([
    ["crates/a/src/lib.rs", 'pub const DATA: &str = "data/fetched/cards.json";\n'],
    ["crates/b/tests/plain.rs", "#[test]\nfn a_test() { let _ = a::DATA; }\n"],
  ]);
  deepStrictEqual(violations, []);
});
