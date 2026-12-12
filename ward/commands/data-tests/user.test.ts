// `crates/` のテストは、本物のデータディレクトリの `user/` を読まない。
//
// `user/` はいつでも空にしてよいので、開発の仕事が読む撮影は `data/dev/eye/sessions/` に写す。
// 接頭辞が `captured_` でも、本物の `user/` を読めば違反にする。
import { deepStrictEqual, ok } from "node:assert";
import { test } from "node:test";

import { found } from "./testing.ts";

/** 本物の `user/` を読んだテストの違反。置き場が `data/dev/eye/sessions/` であることも言う。 */
function isUserRead(line: string): boolean {
  return (
    line.includes("reads the real data directory's user/") &&
    line.includes("data/dev/eye/sessions/")
  );
}

/** `data/user/` の文字列は、接頭辞に関わらず違反にする。 */
await test("a string path in user is a violation with any prefix", () => {
  for (const name of ["captured_probe.rs", "fetched_probe.rs", "plain.rs"]) {
    const violations = found([
      [
        `crates/a/tests/${name}`,
        "#[test]\n" +
          "fn a_test() {\n" +
          '    let _ = std::path::Path::new("data/user/eye/sessions/test8");\n' +
          "}\n",
      ],
    ]);
    ok(
      violations.some((line) => line.includes(`${name}:3`) && isUserRead(line)),
      violations.join("\n"),
    );
  }
});

/** `data_dirs()` から引く3つの場所は、接頭辞に関わらず違反にする。 */
await test("a data_dirs place in user is a violation with any prefix", () => {
  for (const place of ["eye_captures", "eye_sessions", "eye_snaps"]) {
    for (const name of ["captured_probe.rs", "plain.rs"]) {
      const violations = found([
        [
          `crates/a/tests/${name}`,
          `#[test]\nfn a_test() {\n    let _ = data_dirs().${place}();\n}\n`,
        ],
      ]);
      ok(
        violations.some((line) => line.includes(`${name}:3`) && isUserRead(line)),
        `${place}: ${violations.join("\n")}`,
      );
    }
  }
});

/** `DataDirs::from_env(…)` から変数に入れて引く形も違反にする。 */
await test("a DataDirs from the environment bound to a variable is a violation", () => {
  const violations = found([
    [
      "crates/a/tests/captured_probe.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        '    let dirs = cardsim_files::DataDirs::from_env(None).expect("the data root");\n' +
        '    let _ = dirs.eye_sessions().join("test8");\n' +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("captured_probe.rs:4") && isUserRead(line)),
    violations.join("\n"),
  );
});

/** `DataDirs::from_env(…)` から直に引く形も違反にする。 */
await test("a DataDirs from the environment used directly is a violation", () => {
  const violations = found([
    [
      "crates/a/tests/captured_probe.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        "    let _ = cardsim_files::DataDirs::from_env(None)\n" +
        '        .expect("the data root")\n' +
        "        .eye_snaps();\n" +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("captured_probe.rs:5") && isUserRead(line)),
    violations.join("\n"),
  );
});

/** 一時ディレクトリをルートにした `DataDirs` は本物ではないので、違反にしない。 */
await test("a DataDirs rooted at a temporary directory is not a violation", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        '    let temp = std::env::temp_dir().join("cardsim-test");\n' +
        "    let dirs = cardsim_files::DataDirs::new(&temp);\n" +
        "    let _ = dirs.eye_sessions();\n" +
        "    let _ = dirs.eye_snaps();\n" +
        "}\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** 開発の素材の撮影（`data/dev/eye/sessions/`）を読む `captured_` のテストは通る。 */
await test("a test that reads the development captures passes", () => {
  const violations = found([
    [
      "crates/a/tests/captured_probe.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        '    let dirs = cardsim_files::DataDirs::from_env(None).expect("the data root");\n' +
        "    let _ = dirs.dev_eye_sessions();\n" +
        "}\n",
    ],
  ]);
  deepStrictEqual(violations, []);
});

/** 共通の関数が本物の `user/` を読むなら、関数そのものを違反にする。 */
await test("a shared function that reads the real user place is a violation", () => {
  const violations = found([
    [
      "crates/a/tests/common/mod.rs",
      "pub fn sessions() -> std::path::PathBuf {\n" +
        '    let dirs = cardsim_files::DataDirs::from_env(None).expect("the data root");\n' +
        "    dirs.eye_sessions()\n" +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("common/mod.rs") && isUserRead(line)),
    violations.join("\n"),
  );
});

/** `#[cfg(test)]` の中のテストが本物の `user/` を読むなら違反にする。 */
await test("a source test that reads the real user place is a violation", () => {
  const violations = found([
    [
      "crates/a/src/lib.rs",
      "#[cfg(test)]\n" +
        "mod tests {\n" +
        "    #[test]\n" +
        "    fn a_test() {\n" +
        "        let _ = cardsim_files::DataDirs::from_env(None)\n" +
        '            .expect("the data root")\n' +
        "            .eye_captures();\n" +
        "    }\n" +
        "}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("lib.rs") && isUserRead(line)),
    violations.join("\n"),
  );
});

/** 接頭辞の無いテストが `user/` を読んでも、求めるのは `captured_` ではなく置き場の移動だけ。 */
await test("a plain test that reads the real user place is told where the captures are", () => {
  const violations = found([
    [
      "crates/a/tests/plain.rs",
      "#[test]\n" +
        "fn a_test() {\n" +
        '    let _ = std::path::Path::new("data/user/eye/snaps");\n' +
        "}\n",
    ],
  ]);
  deepStrictEqual(violations.length, 1, violations.join("\n"));
  ok(isUserRead(violations[0] ?? ""), violations.join("\n"));
});

/** 違反の行は、ほかのデータを読む行でなく、`user/` を読む行を指す。 */
await test("the violation points at the line that reads the real user place", () => {
  const violations = found([
    [
      "crates/a/tests/captured_probe.rs",
      "#[test]\nfn a_test() {\n" +
        '    let _ = "data/dev/eye/cases";\n' +
        "    let _ = data_dirs().eye_snaps();\n}\n",
    ],
  ]);
  ok(
    violations.some((line) => line.includes("captured_probe.rs:4") && isUserRead(line)),
    violations.join("\n"),
  );
});
