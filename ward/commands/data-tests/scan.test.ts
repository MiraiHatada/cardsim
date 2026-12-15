// データを読む箇所の走査の判定（`data_dirs()` の場所・分けて組み立てたパス）。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { found } from "./testing.ts";

/** `data_dirs()` から開発の素材の撮影を引くテストは `captured_` を求める。 */
await test("a development capture place needs the captured prefix", () => {
  const violations = found([
    [
      "crates/a/tests/fetched_probe.rs",
      "#[test]\nfn a_test() {\n    let _ = data_dirs().dev_eye_sessions();\n}\n",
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

/** `#[ignore]` のテストがデータを読んでも落ちる。走らなくても、公開版にデータを読むコードが残る。 */
await test("an ignored test that reads the data is reported", () => {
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
  ok(
    violations.some((line) => line.includes("plain.rs:4") && line.includes("reads the data")),
    violations.join("\n"),
  );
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
