// `--changed` の分類。外部のプロセスは起こさず、差分とファイルの一覧を渡して確かめる。
//
// 開発のリポジトリにだけある場所は `.devrepo` の `[check]` の節から読むので、テストでは一時の `.devrepo` に実在しない場所（`private/`）を書いて確かめる。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { runProcess } from "../../lib/process.ts";
import {
  CRATE_GRAPH_PATH,
  Graph,
  type Place,
  type Plan,
  PLACES as CODE_PLACES,
  cargoConfigDiffIsCommentOnly,
  changedList,
  commentOnlyFiles,
  diffIsCommentOnly,
  loadCheckPlaces,
  plan,
  rustFiles,
  selectsCrateGraph,
  touchesRules,
} from "./changed.ts";

// 正規の文書のパス。このファイルでは文字列として持つので、印を付ける。
// ward-ignore refs: 検査のパターン
const RULE_DOCUMENT = "docs/rules.md";
// ward-ignore refs: 検査のパターン
const FINGERPRINTS = "docs/official_fingerprints.txt";
// ward-ignore refs: 検査のパターン
const DOCS = "docs/";

/** 開発のリポジトリにだけある場所の作り物。実在しない名前だけを使う。 */
const DEVELOPMENT_PLACES: readonly Place[] = [
  { prefix: "private/", items: [], packages: [], programs: [] },
  { prefix: "private-frames/", items: [], packages: ["cardsim-vision"], programs: [] },
  { prefix: "private-ci/", items: [], packages: [], programs: [] },
];

/** コードが持つ場所と、開発のリポジトリにだけある場所の作り物。 */
const TEST_PLACES = [...CODE_PLACES, ...DEVELOPMENT_PLACES];

/** 記録したルートのワークスペース（`ward/fixtures/` の見本）の依存。 */
async function recordedGraph(): Promise<Graph> {
  const text = await readFile(
    join(import.meta.dirname, "..", "..", "fixtures", "check", "recorded-metadata.json"),
    "utf8",
  );
  const metadata: unknown = JSON.parse(text);
  return graphOf(metadata);
}

/** メタデータから依存の図を作る。`root` は記録した見本の `C:\w`。 */
function graphOf(metadata: unknown): Graph {
  return Graph.fromMetadata("C:\\w", metadata);
}

/** core ← cards ← app ← gui、core ← py の小さなワークスペース。 */
function smallGraph(): Graph {
  const packages = [
    {
      name: "cardsim-core",
      manifest_path: "C:\\w\\crates\\core\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [],
    },
    {
      name: "cardsim-cards",
      manifest_path: "C:\\w\\crates\\cards\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [{ name: "cardsim-core", path: "crates/core" }],
    },
    {
      name: "cardsim-raw",
      manifest_path: "C:\\w\\crates\\raw\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [],
    },
    {
      name: "cardsim-fetch",
      manifest_path: "C:\\w\\crates\\fetch\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [{ name: "cardsim-raw", path: "crates/raw" }],
    },
    {
      name: "cardsim-vision",
      manifest_path: "C:\\w\\crates\\vision\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [],
    },
    {
      name: "cardsim-app",
      manifest_path: "C:\\w\\crates\\app\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [{ name: "cardsim-cards", path: "crates/cards" }],
    },
    {
      name: "cardsim-gui-frame",
      manifest_path: "C:\\w\\crates\\gui-frame\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [{ name: "cardsim-app", path: "crates/app" }],
    },
    {
      name: "cardsim-gui-play",
      manifest_path: "C:\\w\\crates\\gui-play\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [
        { name: "cardsim-app", path: "crates/app" },
        { name: "cardsim-gui-frame", path: "crates/gui-frame" },
      ],
    },
    {
      name: "cardsim-gui-records",
      manifest_path: "C:\\w\\crates\\gui-records\\Cargo.toml",
      targets: [{ kind: ["lib"] }],
      dependencies: [
        { name: "cardsim-app", path: "crates/app" },
        { name: "cardsim-gui-frame", path: "crates/gui-frame" },
        { name: "cardsim-gui-play", path: "crates/gui-play" },
      ],
    },
    {
      name: "cardsim-gui",
      manifest_path: "C:\\w\\crates\\gui\\Cargo.toml",
      targets: [{ kind: ["lib"] }, { kind: ["test"], name: "replay" }],
      dependencies: [
        { name: "cardsim-app", path: "crates/app" },
        { name: "cardsim-gui-frame", path: "crates/gui-frame" },
        { name: "cardsim-gui-play", path: "crates/gui-play" },
        { name: "cardsim-gui-records", path: "crates/gui-records" },
      ],
    },
  ];
  return graphOf({ packages });
}

/** コメントだけの判定を渡さずに分類を見る `plan`。判定そのものは下のテストで見る。 */
function planOf(files: readonly string[], graph: Graph): Plan {
  return plan(files, [], graph, TEST_PLACES);
}

/** 計画の項目（`items` の並び）。 */
function itemsOf(planValue: Plan): readonly string[] {
  return planValue.kind === "items" ? planValue.items : [];
}

/** 計画のパッケージ。 */
function packagesOf(planValue: Plan): readonly string[] {
  return planValue.kind === "items" ? planValue.packages : [];
}

/** 計画のテストプログラム。 */
function programsOf(planValue: Plan): readonly { readonly package: string }[] {
  return planValue.kind === "items" ? planValue.programs : [];
}

/** 記録した差分 `diff` の前後の中身が `before`・`after` のとき、コメントだけと見るか。 */
function commentOnly(diff: string, before: string, after: string): boolean {
  return diffIsCommentOnly(diff, before, after);
}

/**
 * 改名は移動元と移動先の両方を返し、移動元のディレクトリを読むテストを飛ばさない。未追跡のファイルも差分に入り、分類が分からなければ全項目を回す。
 */
await test("a rename lists both paths and an untracked file is a change", () => {
  const diff = "crates/core/src/lib.rs\nprivate/a.json\nfixtures/decks/a.json\n";
  const untracked = ["new.tmp"];
  deepStrictEqual(changedList(diff, untracked), [
    "crates/core/src/lib.rs",
    "fixtures/decks/a.json",
    "new.tmp",
    "private/a.json",
  ]);
  strictEqual(planOf(["new.tmp"], smallGraph()).kind, "everything");
  // 両方の一覧にあるファイルは1度だけ。
  deepStrictEqual(changedList("a.rs\n", ["a.rs"]), ["a.rs"]);
  // コメントだけかを見るのは `.rs` だけ。
  deepStrictEqual(rustFiles(diff), ["crates/core/src/lib.rs"]);
});

/** コメントと空行だけの変更は、コメントだけのファイルとして見分ける。 */
await test("a comment only change is recognized", () => {
  const before = "fn f() {\n    // 古い説明\n    1\n}\n\n// 古い注。\nfn g() {}\n";
  const after = "fn f() {\n    // 新しい説明\n\n    1\n}\n\n// 新しい注。\nfn g() {}\n";
  const diff = `\
diff --git a/comment_only.rs b/comment_only.rs
index 8408793..e8ee481 100644
--- a/comment_only.rs
+++ b/comment_only.rs
@@ -2 +2,2 @@ fn f() {
-    // 古い説明
+    // 新しい説明
+
@@ -6 +7 @@ fn f() {
-// 古い注。
+// 新しい注。
`;
  ok(commentOnly(diff, before, after));
});

/** 文字列の中の `//` を含む行はコード。行の頭が `//` でも、複数行の文字列の内側ならコメントではない。 */
await test("slashes inside a string are not comments", () => {
  const before = 'let s = "http://old";\n';
  const after = 'let s = "http://new";\n';
  const diff = `\
diff --git a/string_slashes.rs b/string_slashes.rs
index 22b1087..fd20539 100644
--- a/string_slashes.rs
+++ b/string_slashes.rs
@@ -1 +1 @@
-let s = "http://old";
+let s = "http://new";
`;
  ok(!commentOnly(diff, before, after));
  const rawBefore = 'let s = r#"\n// 古い\n"#;\n';
  const rawAfter = 'let s = r#"\n// 新しい\n"#;\n';
  const rawDiff = `\
diff --git a/string_lines.rs b/string_lines.rs
index 496e304..4c1b1f0 100644
--- a/string_lines.rs
+++ b/string_lines.rs
@@ -2 +2 @@ let s = r#"
-// 古い
+// 新しい
`;
  ok(!commentOnly(rawDiff, rawBefore, rawAfter));
});

/** 複数行の文字列の中の空行と空白だけの行は文字列の値の一部なので、そのファイルをコメントだけとしない。 */
await test("blank lines inside a string are not comments", () => {
  const before = 'let s = r#"\nfirst\n\nthird\n"#;\n';
  const after = 'let s = r#"\nfirst\n\n\nthird\n"#;\n';
  const diff = `\
diff --git a/string_blank.rs b/string_blank.rs
index 8dd04d4..4a344d4 100644
--- a/string_blank.rs
+++ b/string_blank.rs
@@ -3,0 +4 @@ first
+
`;
  ok(!commentOnly(diff, before, after));
  const spacesBefore = 'let s = r#"\nfirst\n \nthird\n"#;\n';
  const spacesAfter = 'let s = r#"\nfirst\n  \nthird\n"#;\n';
  const spacesDiff = `\
diff --git a/string_spaces.rs b/string_spaces.rs
index 065a733..b774ec0 100644
--- a/string_spaces.rs
+++ b/string_spaces.rs
@@ -3 +3 @@ first
-\x20
+\x20\x20
`;
  ok(!commentOnly(spacesDiff, spacesBefore, spacesAfter));
  // 文字列の外の空行はコメントと同じ。
  const sourceBefore = "fn f() {\n    1\n}\n";
  const sourceAfter = "fn f() {\n\n    1\n}\n";
  const sourceDiff = `\
diff --git a/source_blank.rs b/source_blank.rs
index b45915c..3b8b2b1 100644
--- a/source_blank.rs
+++ b/source_blank.rs
@@ -1,0 +2 @@ fn f() {
+
`;
  ok(commentOnly(sourceDiff, sourceBefore, sourceAfter));
});

/** コードの行が1つでも変わればコメントだけではない。 */
await test("a code change is not comment only", () => {
  const before = "fn f() {\n    // 説明\n    1\n}\n";
  const after = "fn f() {\n    // 説明\n    2\n}\n";
  const diff = `\
diff --git a/code_change.rs b/code_change.rs
index 09c6d34..8643be4 100644
--- a/code_change.rs
+++ b/code_change.rs
@@ -3 +3 @@ fn f() {
-    1
+    2
`;
  ok(!commentOnly(diff, before, after));
});

/** docコメント（`///`・`//!`）は clap のヘルプに使われうるので、変更があればテストを選ぶ。 */
await test("a doc comment change always runs tests", () => {
  const cases: readonly (readonly [string, string, string])[] = [
    [
      "/// 説明\nfn f() {}\n",
      "/// 説明（新）\nfn f() {}\n",
      `\
diff --git a/doc_outer.rs b/doc_outer.rs
index 05cc953..bfdcc17 100644
--- a/doc_outer.rs
+++ b/doc_outer.rs
@@ -1 +1 @@
-/// 説明
+/// 説明（新）
`,
    ],
    [
      "//! 説明\nfn f() {}\n",
      "//! 説明（新）\nfn f() {}\n",
      `\
diff --git a/doc_inner.rs b/doc_inner.rs
index f88c5cf..966a580 100644
--- a/doc_inner.rs
+++ b/doc_inner.rs
@@ -1 +1 @@
-//! 説明
+//! 説明（新）
`,
    ],
    [
      "/// ```\n/// let x = 1;\n/// ```\nfn f() {}\n",
      "/// ```\n/// let x = 2;\n/// ```\nfn f() {}\n",
      `\
diff --git a/doc_code.rs b/doc_code.rs
index 566e5d1..1359e58 100644
--- a/doc_code.rs
+++ b/doc_code.rs
@@ -2 +2 @@
-/// let x = 1;
+/// let x = 2;
`,
    ],
  ];
  for (const [before, after, diff] of cases) {
    ok(!commentOnly(diff, before, after), diff);
  }
  const before = "//// 注\nfn f() {}\n";
  const after = "//// 注（新）\nfn f() {}\n";
  const diff = `\
diff --git a/four_slashes.rs b/four_slashes.rs
index eb7dac4..c806018 100644
--- a/four_slashes.rs
+++ b/four_slashes.rs
@@ -1 +1 @@
-//// 注
+//// 注（新）
`;
  ok(commentOnly(diff, before, after));
});

/** 複数行の `/* *\/` の2行目以降は、`//` で始まってもコメントの行と見なさない。 */
await test("a line inside a block comment is not taken as a comment", () => {
  const before = "/* start\n// end */ fn f() -> i32 { 1 }\n";
  const after = "/* start\n// end */ fn f() -> i32 { 2 }\n";
  const diff = `\
diff --git a/block_comment.rs b/block_comment.rs
index ab239b6..6eac66c 100644
--- a/block_comment.rs
+++ b/block_comment.rs
@@ -2 +2 @@
-// end */ fn f() -> i32 { 1 }
+// end */ fn f() -> i32 { 2 }
`;
  ok(!commentOnly(diff, before, after));
});

/** 変わった行の無い差分（モードだけの変更など）は、コメントだけとしない。 */
await test("a diff without changed lines is not comment only", () => {
  const diff = `\
diff --git a/a.rs b/a.rs
old mode 100644
new mode 100755
`;
  ok(!commentOnly(diff, "fn f() {}\n", "fn f() {}\n"));
});

/** 非ASCIIのパスの `.rs` でも、コメントだけの変更は `commentOnlyFiles` が拾う（引用されたパスを拡張子で見落とさない）。 */
await test("a non-ASCII path with only comment changes is comment only", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-comment-only-"));
  try {
    const git = async (args: readonly string[]): Promise<void> => {
      const result = await runProcess("git", ["-C", root, ...args], root);
      if (result.code !== 0) {
        throw new Error(`git ${args.join(" ")} failed: ${result.stderr.toString("utf8").trim()}`);
      }
    };
    await git(["init", "--quiet"]);
    const file = "検査/日本語.rs";
    await mkdir(join(root, "検査"), { recursive: true });
    await writeFile(join(root, file), "fn f() {\n    // 古い説明\n    1\n}\n", "utf8");
    await git(["add", "--", file]);
    const user = ["-c", "user.name=test", "-c", "user.email=test@example.invalid"];
    await git([...user, "commit", "--quiet", "-m", "base"]);
    await writeFile(join(root, file), "fn f() {\n    // 新しい説明\n    1\n}\n", "utf8");
    deepStrictEqual(await commentOnlyFiles(root, "HEAD"), [file]);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

/** `.cargo/config.toml` の `#` のコメントと空行だけの変更は、コメントだけと見なす。 */
await test("a cargo config comment change is recognized", () => {
  const before = '[env]\nNAME = "value"\n';
  const after = '# 説明\n\n[env]\nNAME = "value"\n';
  const addDiff = `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
index 1111111..2222222 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -0,0 +1,2 @@
+# 説明
+
`;
  ok(cargoConfigDiffIsCommentOnly(addDiff, before, after));
  const editDiff = `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
index 1111111..2222222 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -1 +1 @@
-# 古い説明
+# 新しい説明
`;
  ok(cargoConfigDiffIsCommentOnly(editDiff, "# 古い説明\n", "# 新しい説明\n"));
  const deleteDiff = `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
index 1111111..2222222 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -1,2 +1 @@
-# 説明
-
`;
  ok(cargoConfigDiffIsCommentOnly(deleteDiff, "# 説明\n\n", "\n"));
});

/** `.cargo/config.toml` のキー・値の行、値の後ろの注の行、見出しの行の変更は、コメントだけではない。 */
await test("a cargo config change outside its comments is not comment only", () => {
  const cases: readonly (readonly [string, string, string])[] = [
    [
      'NAME = "old"\n',
      'NAME = "new"\n',
      `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
index 1111111..2222222 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -1 +1 @@
-NAME = "old"
+NAME = "new"
`,
    ],
    [
      'NAME = "value"\n',
      'NAME = "value" # 注\n',
      `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
index 1111111..2222222 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -1 +1 @@
-NAME = "value"
+NAME = "value" # 注
`,
    ],
    [
      "[env]\n",
      "[alias]\n",
      `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
index 1111111..2222222 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -1 +1 @@
-[env]
+[alias]
`,
    ],
  ];
  for (const [before, after, diff] of cases) {
    ok(!cargoConfigDiffIsCommentOnly(diff, before, after), diff);
  }
});

/** 複数行の文字列の印がある `.cargo/config.toml` は、コメントの行だけが変わってもコメントだけとしない。 */
await test("a cargo config with a multiline string is not comment only", () => {
  for (const [before, after] of [
    ['text = """a"""\n# 古い\n', 'text = """a"""\n# 新しい\n'],
    ["text = '''a'''\n# 古い\n", "text = '''a'''\n# 新しい\n"],
    // 印が片側にだけある変更（前だけ・後だけ）。どちらの側も見ていることを確かめる。
    ["x = 1\n# 古い '''\n", "x = 1\n# 新しい\n"],
    ["x = 1\n# 古い\n", 'x = 1\n# 新しい """\n'],
  ] as const) {
    const diff = `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
index 1111111..2222222 100644
--- a/.cargo/config.toml
+++ b/.cargo/config.toml
@@ -2 +2 @@
-# 古い
+# 新しい
`;
    ok(!cargoConfigDiffIsCommentOnly(diff, before, after));
  }
});

/** 変わった行の無い `.cargo/config.toml` の差分（モードだけの変更など）は、コメントだけとしない。 */
await test("a cargo config diff without changed lines is not comment only", () => {
  const diff = `\
diff --git a/.cargo/config.toml b/.cargo/config.toml
old mode 100644
new mode 100755
`;
  ok(!cargoConfigDiffIsCommentOnly(diff, "[env]\n", "[env]\n"));
});

/** ルールを実装するディレクトリの変更を、それ以外と区別する。コメントだけの `.rs` と crate の READMEは数えない。 */
await test("a rule change is told apart from the other places", () => {
  const graph = smallGraph();
  for (const file of [
    "crates/core/src/state.rs",
    "crates/cards/src/lib.rs",
    "crates/belief/src/lib.rs",
    "crates/eumenides/src/lib.rs",
    "crates/encode/src/lib.rs",
    "crates/testcards/src/lib.rs",
  ]) {
    ok(touchesRules([file], [], graph), file);
  }
  for (const file of [
    "crates/app/src/lib.rs",
    "crates/fetch/src/lib.rs",
    "crates/gui/src/lib.rs",
    "crates/kamo/src/lib.rs",
    "crates/probe/tests/card_id_table_cards.rs",
    "ward/commands/check/changed.ts",
    "private/notes.md",
  ]) {
    ok(!touchesRules([file], [], graph), file);
  }
  // crate の READMEは文書なので、重いテストの範囲を広げない。
  for (const file of ["crates/core/README.md", "crates/cards/README.md"]) {
    ok(!touchesRules([file], [], graph), file);
  }
  ok(!touchesRules(["crates/core/src/state.rs"], ["crates/core/src/state.rs"], graph));
});

/** 文書だけの変更は、テキストの検査だけを回す。 */
await test("documents run only the text checks", () => {
  for (const file of [`${DOCS}example-guide.md`, "private/scratchpad.md", "README.md"]) {
    const planValue = planOf([file], smallGraph());
    deepStrictEqual(itemsOf(planValue), ["data-tests", "eol", "ja-style", "refs"], file);
    deepStrictEqual(packagesOf(planValue), [], file);
    deepStrictEqual(programsOf(planValue), [], file);
  }
});

/** crate の READMEだけの変更は文書として扱い、テストを選ばない。READMEは `include_str!` でコードに取り込まない決まり。 */
await test("a crate readme runs only the text checks", () => {
  for (const file of ["crates/core/README.md", "crates/gui/README.md"]) {
    const planValue = planOf([file], smallGraph());
    deepStrictEqual(itemsOf(planValue), ["data-tests", "eol", "ja-style", "refs"], file);
    deepStrictEqual(packagesOf(planValue), [], file);
    deepStrictEqual(programsOf(planValue), [], file);
  }
  // crate のコードと同じ変更に入ったときは、そのパッケージのテストを回す。
  const mixed = planOf(["crates/core/README.md", "crates/core/src/lib.rs"], smallGraph());
  ok(packagesOf(mixed).includes("cardsim-core"));
  ok(itemsOf(mixed).includes("test"));
});

/** `ja-style` は `refs`・`eol` と同じく、どのファイルの変更でも回す。 */
await test("the japanese style is always selected", () => {
  for (const file of [
    "crates/gui/src/lib.rs",
    `${DOCS}example-guide.md`,
    "private/train.py",
    "private/hooks/pre-push.ps1",
    "crates/core/clippy.toml",
    "private-ci/workflows/main.yml",
    "ward/commands/npm-deps.ts",
    "private/hooks/pre-push",
  ]) {
    ok(itemsOf(planOf([file], smallGraph())).includes("ja-style"), file);
  }
});

/** `cardsim-raw` のコードも同じ変更に入ったら、テストはパッケージ全体で回し、プログラム1本に絞らない。 */
await test("the rule document with the raw code runs the whole package", () => {
  const planValue = planOf([RULE_DOCUMENT, "crates/raw/src/lib.rs"], smallGraph());
  deepStrictEqual(packagesOf(planValue), ["cardsim-fetch", "cardsim-raw"]);
  deepStrictEqual(programsOf(planValue), []);
});

/** `ward/` とその設定の変更は `ward-` の項目を選び、Rust の項目は選ばない。 */
await test("ward changes run only the ward items", () => {
  for (const file of [
    "ward/commands/npm-deps.ts",
    "ward/tsconfig.json",
    "package.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    "biome.json",
  ]) {
    const planValue = planOf([file], smallGraph());
    const items = itemsOf(planValue);
    for (const item of [
      "ja-style",
      "crate-deps",
      "crate-graph",
      "refs",
      "ward-types",
      "ward-lint",
      "ward-fmt",
      "ward-test",
      "ward-deps",
      "eol",
    ]) {
      ok(items.includes(item), `${file}: ${item}`);
    }
    for (const item of ["clippy", "clippy-gui", "gui-control", "test"]) {
      ok(!items.includes(item), `${file}: ${item}`);
    }
    deepStrictEqual(packagesOf(planValue), [], file);
  }
});

/** Rust のファイルの変更は `ward-` の項目を選ばない。`ja-style` と `refs` は選ぶ。 */
await test("rust changes do not run the ward items", () => {
  const items = itemsOf(planOf(["crates/raw/src/lib.rs"], smallGraph()));
  for (const item of [
    "crate-deps",
    "crate-graph",
    "ward-types",
    "ward-lint",
    "ward-fmt",
    "ward-test",
    "ward-deps",
  ]) {
    ok(!items.includes(item), item);
  }
  ok(items.includes("ja-style"));
  ok(items.includes("refs"));
});

/** 何も選ばない場所（学習のコードなど）は、変えても何も回さない。 */
await test("a silent place runs nothing", () => {
  const planValue = planOf(["private/train_value.py"], smallGraph());
  deepStrictEqual(packagesOf(planValue), []);
  ok(!itemsOf(planValue).includes("test"));
});

/** テストのパッケージを選ぶ場所は、そのパッケージのテストを回す。 */
await test("a package place runs the tests of its package", () => {
  const planValue = planOf(["private-frames/frame.png"], smallGraph());
  deepStrictEqual(packagesOf(planValue), ["cardsim-vision"]);
  ok(itemsOf(planValue).includes("test"));
});

/** 依存の検査は、パッケージの `Cargo.toml` か、`ward/`（許可の一覧と判定のコード）が変わったときだけ回す。 */
await test("the dependency check runs for a manifest or the allowed list", () => {
  for (const [file, runs] of [
    ["crates/core/Cargo.toml", true],
    ["ward/rules/allowed-crates.ts", true],
    ["ward/commands/crate-deps.ts", true],
    ["crates/core/src/lib.rs", false],
    ["crates/app/src/lib.rs", false],
    ["private/scratchpad.md", false],
  ] as const) {
    ok(itemsOf(planOf([file], smallGraph())).includes("crate-deps") === runs, file);
  }
});

/** crate の依存の図は、マニフェスト・図そのもの・図を作るコードが変わったときだけ回す。 */
await test("the crate graph runs only for a manifest the graph or its code", () => {
  const graph = smallGraph();
  ok(selectsCrateGraph("Cargo.toml", graph));
  ok(selectsCrateGraph("crates/core/Cargo.toml", graph));
  ok(!selectsCrateGraph("other/tool/Cargo.toml", graph));
  for (const file of ["crates/core/Cargo.toml", CRATE_GRAPH_PATH, "ward/lib/crates.ts"]) {
    ok(itemsOf(planOf([file], graph)).includes("crate-graph"), file);
  }
  for (const file of [
    "crates/core/src/lib.rs",
    "crates/app/src/lib.rs",
    "private/tool/src/main.rs",
    "private/tool/Cargo.toml",
    "private/scratchpad.md",
  ]) {
    ok(!itemsOf(planOf([file], graph)).includes("crate-graph"), file);
  }
});

/** どの crate からも依存されない crate は自分のテストだけを回し、画面なら実ウィンドウのテストも回す。 */
await test("a leaf crate tests only itself", () => {
  const planValue = planOf(["crates/gui/src/lib.rs"], smallGraph());
  deepStrictEqual(packagesOf(planValue), ["cardsim-gui"]);
  ok(itemsOf(planValue).includes("clippy-gui"));
  ok(itemsOf(planValue).includes("gui-control"));
});

/** example のファイルは、そのパッケージのテストとして分類する。 */
await test("an example belongs to its package", () => {
  for (const [path, packageName] of [
    ["crates/fetch/examples/fetch_cards.rs", "cardsim-fetch"],
    ["crates/vision/examples/eye.rs", "cardsim-vision"],
  ] as const) {
    const planValue = planOf([path], smallGraph());
    deepStrictEqual(packagesOf(planValue), [packageName], path);
    ok(itemsOf(planValue).includes("test"), path);
  }
});

/** 画面の crate や `crates/app` が変われば `gui-control` を選ぶ。 */
await test("the control test runs when a screen crate or its data changes", () => {
  for (const file of [
    "crates/gui/src/play/mod.rs",
    "crates/gui-frame/src/lib.rs",
    "crates/gui-play/src/lib.rs",
    "crates/gui-records/src/lib.rs",
    "crates/app/src/cards.rs",
  ]) {
    ok(itemsOf(planOf([file], smallGraph())).includes("gui-control"), file);
  }
});

/** core の変更は、依存するすべてのパッケージのテストと、外側の検査を選ぶ。 */
await test("the core reaches every dependent and the outer checks", () => {
  const planValue = planOf(["crates/core/src/state.rs"], smallGraph());
  const packages = packagesOf(planValue);
  for (const packageName of ["cardsim-core", "cardsim-cards", "cardsim-gui"]) {
    ok(packages.includes(packageName), packageName);
  }
  for (const item of ["clippy-gui", "test"]) {
    ok(itemsOf(planValue).includes(item), item);
  }
});

/** コメントだけの `.rs` はテストを選ばず、`fmt`・`clippy` といつも選ぶ項目だけを選ぶ。 */
await test("a comment only change runs no tests", () => {
  const file = "crates/core/src/state.rs";
  const comments = [file];
  const planValue = plan([file], comments, smallGraph(), TEST_PLACES);
  deepStrictEqual(itemsOf(planValue), ["clippy", "data-tests", "eol", "fmt", "ja-style", "refs"]);
  deepStrictEqual(packagesOf(planValue), []);
  deepStrictEqual(programsOf(planValue), []);
  deepStrictEqual(planValue.kind === "items" ? planValue.commentOnly : [], comments);
});

/** コメントだけの `.cargo/config.toml` は、テストも `fmt`・`clippy` も選ばず、いつも選ぶ項目と `ja-style` だけになる。 */
await test("a comment only cargo config runs only the usual checks", () => {
  const file = ".cargo/config.toml";
  const planValue = plan([file], [file], smallGraph(), TEST_PLACES);
  deepStrictEqual(itemsOf(planValue), ["data-tests", "eol", "ja-style", "refs"]);
  deepStrictEqual(packagesOf(planValue), []);
  deepStrictEqual(programsOf(planValue), []);
});

/** コメントだけの一覧に無い `.cargo/config.toml` は、分からないファイルと同じく全項目を回す。
 * 新しく作ったファイルは `commentOnlyFiles` が一覧に入れないので、ここに当たる。 */
await test("a cargo config change outside its comments runs everything", () => {
  strictEqual(plan([".cargo/config.toml"], [], smallGraph(), TEST_PLACES).kind, "everything");
});

/** コメントだけの `.cargo/config.toml` と振る舞いを変えるファイルが混ざったら、振る舞いを変える側だけをテストする。 */
await test("a comment only cargo config is left out of a mixed change", () => {
  const file = ".cargo/config.toml";
  const planValue = plan([file, "crates/gui/src/lib.rs"], [file], smallGraph(), TEST_PLACES);
  deepStrictEqual(packagesOf(planValue), ["cardsim-gui"]);
  ok(itemsOf(planValue).includes("test"));
});

/** 画面の crate のコメントだけのファイルは、`clippy` と `clippy-gui` を選ぶ。 */
await test("a comment only gui change runs the control clippy", async () => {
  const file = "crates/gui/src/play/mod.rs";
  const planValue = plan([file], [file], smallGraph(), TEST_PLACES);
  const items = itemsOf(planValue);
  for (const item of ["clippy", "clippy-gui", "fmt"]) {
    ok(items.includes(item), item);
  }
  ok(!items.includes("test"), items.join(","));
  ok(!items.includes("gui-control"), items.join(","));
  deepStrictEqual(packagesOf(planValue), []);
  deepStrictEqual(programsOf(planValue), []);
  // 入口のほかの画面の crate でも同じ。
  const graph = await recordedGraph();
  const part = "gui/src/lib.rs";
  ok(itemsOf(plan([part], [part], graph, TEST_PLACES)).includes("clippy-gui"));
});

/** コメントだけのファイルと、振る舞いを変えるファイルが混ざったら、変える側だけをテストする。 */
await test("a comment only file is left out of a mixed change", () => {
  const planValue = plan(
    ["crates/core/src/state.rs", "crates/gui/src/lib.rs"],
    ["crates/core/src/state.rs"],
    smallGraph(),
    TEST_PLACES,
  );
  deepStrictEqual(packagesOf(planValue), ["cardsim-gui"]);
});

/** 分類できない `.rs` は、コメントだけでも分からないファイルとして全項目を回す。 */
await test("an unclassified comment only file runs everything", () => {
  strictEqual(
    plan(["somewhere/new.rs"], ["somewhere/new.rs"], smallGraph(), TEST_PLACES).kind,
    "everything",
  );
});

/** 知らないファイルは全項目を回す。 */
await test("an unknown file runs everything", () => {
  for (const file of ["Cargo.lock", "clippy.toml", "somewhere/new.rs"]) {
    strictEqual(planOf([file], smallGraph()).kind, "everything", file);
  }
});

/** ルールの文書と公式の文面のフィンガープリントの一覧の変更は、そのテスト1本だけを選ぶ。 */
await test("the rule document runs only its fingerprint test", () => {
  for (const file of [RULE_DOCUMENT, FINGERPRINTS]) {
    const planValue = planOf([file], smallGraph());
    deepStrictEqual(packagesOf(planValue), [], file);
    deepStrictEqual(
      programsOf(planValue).map((program) => program.package),
      ["cardsim-raw"],
      file,
    );
    deepStrictEqual(
      programsOf(planValue).map(
        (program) => `cargo test -p ${program.package} --test fetched_official_fingerprints`,
      ),
      ["cargo test -p cardsim-raw --test fetched_official_fingerprints"],
      file,
    );
    ok(itemsOf(planValue).includes("test"), file);
    for (const item of ["fmt", "clippy", "clippy-gui", "gui-control"]) {
      ok(!itemsOf(planValue).includes(item), `${file}: ${item}`);
    }
  }
});

/** パッケージの `CARGO_PKG_*` は、版を major・minor・patch・pre に分ける。 */
await test("the package env splits the version", () => {
  const graph = graphOf({
    packages: [
      {
        name: "sample",
        version: "1.2.3-rc.1+build",
        authors: ["a", "b"],
        description: "text",
        manifest_path: "C:\\w\\sample\\Cargo.toml",
      },
    ],
  });
  const env = new Map(graph.envOf("sample"));
  strictEqual(env.get("CARGO_PKG_NAME"), "sample");
  strictEqual(env.get("CARGO_PKG_VERSION"), "1.2.3-rc.1+build");
  strictEqual(env.get("CARGO_PKG_VERSION_MAJOR"), "1");
  strictEqual(env.get("CARGO_PKG_VERSION_MINOR"), "2");
  strictEqual(env.get("CARGO_PKG_VERSION_PATCH"), "3");
  strictEqual(env.get("CARGO_PKG_VERSION_PRE"), "rc.1");
  strictEqual(env.get("CARGO_PKG_AUTHORS"), "a:b");
  strictEqual(env.get("CARGO_PKG_DESCRIPTION"), "text");
  strictEqual(env.get("CARGO_PKG_README"), "");
});

/** パッケージのディレクトリは、ルートからの `/` 区切りの相対パス。 */
await test("the package directories are relative to the root", async () => {
  const graph = await recordedGraph();
  strictEqual(graph.dirs.get("a"), "a");
  strictEqual(graph.dirs.get("cardsim-gui-play"), "gui");
  strictEqual(graph.packageOfManifest("C:\\w\\fetch\\Cargo.toml"), "cardsim-fetch");
});

/** 選ぶパッケージは `cargo metadata` の順で、`null` ならすべて。 */
await test("the selected packages keep the metadata order", async () => {
  const graph = await recordedGraph();
  deepStrictEqual(graph.selectedPackages(null), [
    "a",
    "cardsim-probe",
    "cardsim-fetch",
    "cardsim-gui-play",
  ]);
  deepStrictEqual(graph.selectedPackages(["cardsim-fetch", "a"]), ["a", "cardsim-fetch"]);
});

/** ワークスペースのメンバーでないディレクトリの変更は分類できない。 */
await test("a file outside the workspace runs everything", async () => {
  strictEqual(plan(["b/src/lib.rs"], [], await recordedGraph(), TEST_PLACES).kind, "everything");
});

/** ループとCIのファイルは、テストも項目を選ばない。 */
await test("the loop and ci files select no tests", () => {
  for (const file of [
    "private/loop-models.json",
    "private-ci/workflows/main.yml",
    "private-ci/actions/build/action.yml",
  ]) {
    const planValue = planOf([file], smallGraph());
    deepStrictEqual(packagesOf(planValue), [], file);
    ok(!itemsOf(planValue).includes("test"), file);
  }
});

/** 一時の `.devrepo` を置いて、本体を走らせる。 */
async function inTemporaryRepo(
  text: string | null,
  body: (root: string) => Promise<void>,
): Promise<void> {
  const root = await mkdtemp(join(tmpdir(), "ward-check-"));
  if (text !== null) {
    await writeFile(join(root, ".devrepo"), text);
  }
  try {
    await body(root);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

/** 目印の無い（公開版の）チェックアウトでは、開発のリポジトリにだけある場所は無い。 */
await test("the public shape has no development places", async () => {
  await inTemporaryRepo(null, async (root) => {
    deepStrictEqual(await loadCheckPlaces(root), []);
  });
});

/** `[check]` の節の2種類の行を読む。 */
await test("the check section reads the two kinds of places", async () => {
  await inTemporaryRepo(
    "[check]\n# 何も選ばない。\nnothing\tprivate/\ntest-packages\tprivate-frames/ cardsim-vision\n",
    async (root) => {
      const places = await loadCheckPlaces(root);
      deepStrictEqual(
        places.map((place) => [place.prefix, place.packages]),
        [
          ["private/", []],
          ["private-frames/", ["cardsim-vision"]],
        ],
      );
    },
  );
});

/** `.devrepo` があるのに `[check]` が無ければ誤り。 */
await test("a development checkout without the check section is an error", async () => {
  await inTemporaryRepo("[refs]\nroot-document\tAGENTS.md\n", async (root) => {
    await rejectsWith(() => loadCheckPlaces(root), /\[check\] is missing/u);
  });
});

/** 知らない種類は誤り。 */
await test("an unknown check kind is an error", async () => {
  await inTemporaryRepo("[check]\nmystery\tprivate/\n", async (root) => {
    await rejectsWith(() => loadCheckPlaces(root), /unknown kind in \[check\]/u);
  });
});

/** コードの場所と重なる前置きは誤り。 */
await test("a place that overlaps the code places is an error", async () => {
  await inTemporaryRepo("[check]\nnothing\tward/\n", async (root) => {
    await rejectsWith(() => loadCheckPlaces(root), /overlaps/u);
  });
});

/** 節の中の場所どうしは入れ子になってよい。そのファイルは、当たった場所すべてを選ぶ。 */
await test("nested development places select both", async () => {
  await inTemporaryRepo(
    "[check]\n" +
      "items\tprivate/ vase\n" +
      "test-packages\tprivate/eye/labels/ cardsim-vision\n" +
      "[items]\n" +
      "vase\trun check\n",
    async (root) => {
      const places = [...CODE_PLACES, ...(await loadCheckPlaces(root))];
      const planValue = plan(["private/eye/labels/board/labels.json"], [], smallGraph(), places);
      ok(itemsOf(planValue).includes("vase"), itemsOf(planValue).join(","));
      deepStrictEqual(packagesOf(planValue), ["cardsim-vision"]);
    },
  );
});

/** 読んだ場所で分類すると、`.devrepo` のパッケージがテストに選ばれる。 */
await test("a place from the devrepo selects its packages", async () => {
  await inTemporaryRepo(
    "[check]\ntest-packages\tprivate-frames/ cardsim-vision\n",
    async (root) => {
      const places = [...CODE_PLACES, ...(await loadCheckPlaces(root))];
      const planValue = plan(["private-frames/frame.png"], [], smallGraph(), places);
      deepStrictEqual(packagesOf(planValue), ["cardsim-vision"]);
    },
  );
});

/** `items` の行の場所は、書いた項目だけを選び、テストのパッケージを選ばない。 */
await test("an items place from the devrepo selects only its check items", async () => {
  await inTemporaryRepo("[check]\nitems\tloop-tool/ ward-test\n", async (root) => {
    const places = [...CODE_PLACES, ...(await loadCheckPlaces(root))];
    const planValue = plan(["loop-tool/cli.ts"], [], smallGraph(), places);
    ok(itemsOf(planValue).includes("ward-test"), itemsOf(planValue).join(","));
    for (const item of ["ward-lint", "ward-types", "clippy", "test", "fmt"]) {
      ok(!itemsOf(planValue).includes(item), item);
    }
    deepStrictEqual(packagesOf(planValue), []);
  });
});

/** `items` の行は、同じ `.devrepo` の `[items]` の項目の名前も書ける。 */
await test("an items line may name an item of the items section", async () => {
  await inTemporaryRepo(
    "[check]\nitems\tloop-tool/ yard\n[items]\nyard\trun check\n",
    async (root) => {
      const places = [...CODE_PLACES, ...(await loadCheckPlaces(root))];
      const planValue = plan(["loop-tool/cli.ts"], [], smallGraph(), places);
      ok(itemsOf(planValue).includes("yard"), itemsOf(planValue).join(","));
      deepStrictEqual(packagesOf(planValue), []);
    },
  );
});

/** `items` の行は、場所と知っている項目の両方が要る。 */
await test("an items line without items or with an unknown item is an error", async () => {
  await inTemporaryRepo("[check]\nitems\tloop-tool/\n", async (root) => {
    await rejectsWith(() => loadCheckPlaces(root), /a place and its check items/u);
  });
  await inTemporaryRepo("[check]\nitems\tloop-tool/ ward-tests\n", async (root) => {
    await rejectsWith(() => loadCheckPlaces(root), /unknown check item in \[check\]: ward-tests/u);
  });
});

/** 例外の文を確かめる。 */
async function rejectsWith(operation: () => Promise<unknown>, pattern: RegExp): Promise<void> {
  try {
    await operation();
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    ok(pattern.test(message), message);
    return;
  }
  throw new Error("the operation did not fail");
}
