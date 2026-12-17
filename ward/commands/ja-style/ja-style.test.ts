// `ja-style` の判定と、差分・コメントの読みのテスト。
//
// 見本と期待値は手で数えた値で書き、git と Python は起こさない。
import assert from "node:assert/strict";
import { test } from "node:test";

import { type ChangedFile, forkPoint, newFiles, parseChangedLines } from "./diff.ts";
import { run } from "./ja-style.ts";
import { inScope } from "./path.ts";
import { continuationIsMarked, copyBody, proseByLine } from "./prose.ts";
import { pythonProseOfOutput } from "./python.ts";
import { readWorktree } from "./read.ts";
import { Findings, checkLine, noteLine } from "./rules.ts";
import { fixWidthLines, splitWidthLines } from "./wrap.ts";
import { parseDevRepo } from "../../lib/devrepo.ts";
import { charsOf } from "../../lib/ja-style-read.ts";
import { devRepoText, INTERNAL } from "../refs/testing.ts";
import { refsWords } from "../refs/words-read.ts";
import { displayWidth } from "../../lib/width.ts";

/** 1行の違反の種類。 */
function kinds(text: string): string[] {
  return checkLine(charsOf(text), true, false).map((hit) => hit.kind);
}

/** 1行の注意の種類。 */
function noteKinds(text: string): string[] {
  return noteLine(charsOf(text)).map((hit) => hit.kind);
}

/** コメントとして読まれた `number` 行の本文。 */
function textOn(prose: Map<number, string>, number: number): string {
  const text = prose.get(number);
  if (text === undefined) {
    throw new Error(`no prose on line ${number}`);
  }
  return text;
}

/** `number` 行がコメントとして読まれたときの違反。コメントでなければ空。 */
function commentKinds(prose: Map<number, string>, number: number): string[] {
  const text = prose.get(number);
  return text === undefined ? [] : kinds(text);
}

/** 変わった行 `numbers` の判定の報告。 */
function checkLines(
  path: string,
  numbers: readonly number[],
  content: string,
): { readonly code: number; readonly printed: string } {
  const lines = content.split("\n");
  const prose = proseByLine(path, lines);
  const findings = new Findings();
  findings.checkFile({ path, lines: [...numbers] }, lines, prose);
  const report = findings.write();
  return { code: report.code, printed: report.text };
}

/** 差分 `diff` の、検査するファイルを `contents`（パスと中身）で判定し、終了コードと報告を返す。 */
function checkChanges(
  diff: string,
  contents: readonly (readonly [string, string])[],
): { readonly code: number; readonly printed: string } {
  const findings = new Findings();
  for (const file of parseChangedLines(diff)) {
    if (!inScope(file.path)) {
      continue;
    }
    const content = contents.find(([path]) => path === file.path)?.[1];
    if (content === undefined) {
      throw new Error(`no contents for ${file.path}`);
    }
    const lines = content.split("\n");
    findings.checkFile(file, lines, proseByLine(file.path, lines));
  }
  const report = findings.write();
  return { code: report.code, printed: report.text };
}

await test("a space between a number and Japanese is a violation", () => {
  assert.deepEqual(kinds("1 枚のカードを引く。"), ["space"]);
  assert.deepEqual(kinds("1枚のカードを引く。"), []);
  assert.deepEqual(kinds("20 ダメージを受ける。"), ["space"]);
  assert.deepEqual(kinds("2026-10-31 に確かめた。"), ["space"]);
});

await test("a space between a variable and Japanese is a violation", () => {
  assert.deepEqual(kinds("n となる。"), ["space"]);
  assert.deepEqual(kinds("呼ぶ時点の i は字句の始まり。"), ["space", "space"]);
  assert.deepEqual(kinds("nとなる。"), []);
  assert.deepEqual(kinds("X に数える。"), ["space"]);
  assert.deepEqual(kinds("Xに数える。"), []);
});

await test("a space between an abbreviation and Japanese is a violation", () => {
  assert.deepEqual(kinds("MCTS で探索する。"), ["space"]);
  assert.deepEqual(kinds("MCTSで探索する。"), []);
  assert.deepEqual(kinds("PP の残り。"), ["space"]);
  assert.deepEqual(kinds("BCP-47 の範囲。"), ["space"]);
  assert.deepEqual(kinds("BCP-47の範囲。"), []);
});

await test("a space around an English word is allowed", () => {
  assert.deepEqual(kinds("enemy へのダメージ。"), []);
  assert.deepEqual(kinds("Game から読む。"), []);
  assert.deepEqual(kinds("runner と共有する。"), []);
  assert.deepEqual(kinds("x86 の命令。"), []);
});

await test("a space around a code span is allowed", () => {
  assert.deepEqual(kinds("`1` 枚を引く。"), []);
  assert.deepEqual(kinds("1 `枚` を引く。"), []);
  assert.deepEqual(kinds("`X = 0` で初期化する。"), []);
  assert.deepEqual(kinds("`n` となる。"), []);
  assert.deepEqual(kinds("3 `枚` を捨てる。"), []);
});

await test("an English phrase keeps its spaces", () => {
  assert.deepEqual(kinds("キーワードの RUSH WARD は働く。"), []);
  assert.deepEqual(kinds("キーワードの RUSH|WARD は働く。"), []);
});

await test("an underscore continues the word before an English phrase", () => {
  assert.deepEqual(kinds("foo_123 RUSH は働く。"), []);
  assert.deepEqual(kinds("foo_ RUSH は働く。"), []);
  assert.deepEqual(kinds("x_123 RUSH は働く。"), []);
});

await test("an English phrase is read from the side of the match", () => {
  assert.deepEqual(kinds("core は BCP-47 の前。"), ["space"]);
  assert.deepEqual(kinds("MPL-2.0 は改変しない依存としてだけ。"), ["space"]);
  // 「の」は前後とも空白を挟んで英語の語があるので、どちらの向きも英語の句と読んで数えない。
  assert.deepEqual(kinds("追記（BCP-47 の P7）"), []);
});

await test("a space before a token is also a violation", () => {
  assert.deepEqual(kinds("残りは 3。"), ["space"]);
  assert.deepEqual(kinds("残りは3。"), []);
  // 両側に日本語があるときは、前後の両方を1件ずつ数える。
  assert.deepEqual(kinds("日 3 日"), ["space", "space"]);
});

await test("bold in a comment is a violation", () => {
  assert.deepEqual(kinds("**強調**する。"), ["bold"]);
  assert.deepEqual(kinds("これは**強調**です。"), ["bold"]);
  assert.deepEqual(kinds("強調する。"), []);
});

await test("english-only bold in a comment is a violation", () => {
  assert.deepEqual(kinds("これは**important**です。"), ["bold"]);
  assert.deepEqual(kinds("**word** を直す。"), ["bold"]);
});

await test("bold with a one-character or a line-separator inside is a violation", () => {
  assert.deepEqual(kinds("**強** する。"), ["bold"]);
  assert.deepEqual(kinds("**あ\u2028い** と書く。"), ["bold"]);
});

await test("bold letters that are part of code are not bold", () => {
  assert.deepEqual(kinds("乱数は xoshiro256** を使う。"), []);
  assert.deepEqual(kinds("**kwargs を渡す。"), []);
  assert.deepEqual(kinds("`**強調**` と書く。"), []);
});

await test("bold in a document is allowed", () => {
  assert.deepEqual(checkLine(charsOf("**強調**する。"), false, false), []);
});

await test("a dash joining two sentences is a violation", () => {
  assert.deepEqual(kinds("記録した値 — 変身が置き換える。"), ["dash"]);
  assert.deepEqual(kinds("分かった——誘発する能力。"), ["dash"]);
  assert.deepEqual(kinds("値―置き換える。"), ["dash"]);
  assert.deepEqual(kinds("記録の値 —"), ["dash"]);
});

await test("a dash around english or a url is allowed", () => {
  assert.deepEqual(kinds("Alpha — 四枚の見出し。"), []);
  assert.deepEqual(kinds("`Spec` — 説明。"), []);
  assert.deepEqual(kinds("見出し — https://example.invalid/terms（取得）"), []);
  assert.deepEqual(kinds("| 今 | 357,774 | — | — |"), []);
  assert.deepEqual(kinds("範囲は10—20枚。"), []);
  assert.deepEqual(kinds("### 補足：名前の版 — 版"), ["dash"]);
});

await test("a space in a heading is allowed", () => {
  assert.deepEqual(checkLine(charsOf("# GUI 画面の改善"), false, true), []);
});

await test("a dash in a heading is allowed", () => {
  assert.deepEqual(checkLine(charsOf("### 補足：名前の版 — 版"), true, true), []);
});

await test("a parenthesis that does not close on the line is a violation", () => {
  assert.deepEqual(kinds("説明（補足が続く"), ["paren"]);
  assert.deepEqual(kinds("説明（補足）が続く"), []);
  assert.deepEqual(kinds("fn f(x: u8) を呼ぶ"), []);
  assert.deepEqual(kinds("fn f(x: u8 を呼ぶ"), ["paren"]);
  assert.deepEqual(kinds("説明）だけの行"), []);
  assert.deepEqual(kinds("`f(x` を呼ぶ。"), []);
  assert.deepEqual(kinds("（外（内）"), ["paren"]);
  assert.deepEqual(kinds("（外（内））"), []);
});

await test("banned words are violations", () => {
  assert.deepEqual(kinds("文面の指紋を取る。"), ["banned-word"]);
  assert.deepEqual(kinds("大域の状態。"), ["banned-word"]);
  assert.deepEqual(kinds("トライブを持つ。"), ["banned-word"]);
  assert.deepEqual(kinds("カードの台本。"), ["banned-word"]);
  assert.deepEqual(kinds("文面のフィンガープリントを取る。"), []);
  assert.deepEqual(kinds("`指紋` → `フィンガープリント`"), []);
});

await test("count phrases and old implementation words are notes", () => {
  assert.deepEqual(noteKinds("1つの問題。"), ["note-count"]);
  assert.deepEqual(noteKinds("一つの問題。"), ["note-count"]);
  assert.deepEqual(noteKinds("1人のプレイヤー。"), ["note-count"]);
  assert.deepEqual(noteKinds("カードが持つ能力。"), []);
  assert.deepEqual(noteKinds("昔の実装。"), ["note-history"]);
  assert.deepEqual(noteKinds("以前はこうだった。"), ["note-history"]);
  assert.deepEqual(noteKinds("前と同じに進む。"), ["note-history"]);
  assert.deepEqual(noteKinds("今の実装。"), []);
  assert.deepEqual(kinds("1つの問題。"), []);
});

await test("a history word inside another word is not a note", () => {
  assert.deepEqual(noteKinds("名前と同じに進む。"), []);
  assert.deepEqual(noteKinds("直前と同じ値。"), []);
  assert.deepEqual(noteKinds("午前と同じ。"), []);
  assert.deepEqual(noteKinds("手前と同じ。"), []);
  assert.deepEqual(noteKinds("大昔の話。"), []);
});

await test("a history word after a boundary is a note", () => {
  assert.deepEqual(noteKinds("前と同じに進む。"), ["note-history"]);
  assert.deepEqual(noteKinds("これは前と同じ。"), ["note-history"]);
  assert.deepEqual(noteKinds("「前と同じ」と書く。"), ["note-history"]);
  assert.deepEqual(noteKinds("以前はこうだった。"), ["note-history"]);
  assert.deepEqual(noteKinds("従来の方法。"), ["note-history"]);
});

await test("a history word after a temporal word is a note", () => {
  assert.deepEqual(noteKinds("以前と同じに進む。"), ["note-history"]);
  assert.deepEqual(noteKinds("一年前と同じ値。"), ["note-history"]);
  assert.deepEqual(noteKinds("変更前と同じ値。"), ["note-history"]);
});

await test("a history word in a card name is not a note", () => {
  assert.deepEqual(noteKinds("『昔の試験』を場に出す。"), []);
  assert.deepEqual(noteKinds("『昔の試験』は昔の実装。"), ["note-history"]);
  // 閉じない `『` は行の終わりまでを名とみなす。
  assert.deepEqual(noteKinds("『昔の試験のように書く。"), []);
});

await test("a count note in a card name is still a note", () => {
  assert.deepEqual(noteKinds("『1つの試験』。"), ["note-count"]);
});

await test("a temporal word after a kanji noun is a note", () => {
  assert.deepEqual(noteKinds("第6弾以前の環境。"), ["note-history"]);
  assert.deepEqual(noteKinds("発売日以前は別の値だった。"), ["note-history"]);
});

await test("rust trailing comments are read and strings are not", () => {
  const prose = proseByLine("a.rs", ['let s = "// 1 枚";', "let x = 1; // 1 枚"]);
  assert.equal(prose.get(1), undefined);
  assert.equal(prose.get(2), " 1 枚");
});

await test("rust doc comments drop their markers", () => {
  const prose = proseByLine("a.rs", ["/// 1 枚", "//! 1 枚", "// 1 枚"]);
  assert.equal(prose.get(1), " 1 枚");
  assert.equal(prose.get(2), " 1 枚");
  assert.equal(prose.get(3), " 1 枚");
});

await test("a string spanning lines is not a comment", () => {
  const prose = proseByLine("a.rs", [
    "fn template() -> String {",
    "    format!(",
    '        "//! 説明 1 枚',
    "// ｜続きの行 1 枚",
    '")',
    "}",
    "// 1 枚",
  ]);
  assert.deepEqual([...prose.keys()], [7]);
});

await test("a raw string spanning lines is not a comment but its tail is", () => {
  const prose = proseByLine("a.rs", ['let s = r#"', "// 1 枚", '"#; // 2 枚', "// 3 枚"]);
  assert.equal(prose.get(2), undefined);
  assert.equal(prose.get(3), " 2 枚");
  assert.equal(prose.get(4), " 3 枚");

  const plain = proseByLine("a.rs", ['let s = r"', "// 1 枚", '";', "// 2 枚"]);
  assert.equal(plain.get(2), undefined);
  assert.equal(plain.get(4), " 2 枚");
});

await test("rust block comments are read", () => {
  const prose = proseByLine("a.rs", ["/* 1 枚", "   2 枚 */", "let x = 1;"]);
  assert.equal(prose.get(1), " 1 枚");
  assert.equal(prose.get(2), "   2 枚 ");
});

await test("python comments and docstrings are read", () => {
  // Python の出力（`{パス: {行番号: 本文}}`）で、`a.py` に次の6行を渡したときのもの。
  // docstring・行末のコメント・文字列の中の `#`・関数の docstring を含む。文字列の中の `#` の行は来ない。
  // `"""説明 1 枚。"""`・`x = 1  # 注 1 枚`・`y = "# 1 枚"`・`def f():`・`    """補足 1 枚。"""`・`    return 1`
  const stdout =
    '{"a.py": {"2": "# 注 1 枚", "1": "\\"\\"\\"説明 1 枚。\\"\\"\\"", "5": "    \\"\\"\\"補足 1 枚。\\"\\"\\""}}\n';
  const files = pythonProseOfOutput(stdout);
  assert.deepEqual([...files.keys()], ["a.py"]);
  const prose = files.get("a.py") ?? new Map<number, string>();
  assert.equal(prose.get(1), '"""説明 1 枚。"""');
  assert.equal(prose.get(2), "# 注 1 枚");
  assert.equal(prose.get(3), undefined);
  assert.equal(prose.get(5), '    """補足 1 枚。"""');
});

await test("python output that is not an object is an error", () => {
  assert.throws(() => pythonProseOfOutput("[]"), /not an object/u);
  assert.throws(() => pythonProseOfOutput("{"), /cannot read the python docstrings/u);
});

await test("powershell comments are read and strings are not", () => {
  const prose = proseByLine("a.ps1", ['$x = "# 1 枚"', "# 1 枚", "<# 1 枚 #>"]);
  assert.deepEqual([...prose.keys()], [2, 3]);
});

await test("toml comments are read and strings are not", () => {
  const prose = proseByLine("a.toml", [
    "# 1 枚",
    "a = 1 # 1 枚",
    'b = "# 1 枚"',
    'c = "a\\"# 1 枚"',
    "d = '# 1 枚'",
    'e = """',
    "# 1 枚",
    '"""',
    "f = '''",
    "# 1 枚",
    "'''",
    'g = """1 枚""" # 1 枚',
    'h = """"1 枚"""" # 1 枚',
  ]);
  assert.deepEqual(commentKinds(prose, 1), ["space"]);
  assert.deepEqual(commentKinds(prose, 2), ["space"]);
  for (let number = 3; number <= 11; number += 1) {
    assert.deepEqual(commentKinds(prose, number), [], `${number}`);
  }
  // 複数行の文字列が同じ行で閉じ、その後のコメントだけを読む。
  assert.deepEqual(commentKinds(prose, 12), ["space"]);
  // 閉じる印の直前に引用符を1つ置いた形でも、その後のコメントを読む。
  assert.deepEqual(commentKinds(prose, 13), ["space"]);
});

await test("a japanese comment in a public config file is a violation", () => {
  const content = '# 1枚を引く。\na = "1枚" # Draw one.\n# Draw one.\n';
  const lines = content.split("\n");
  const words = refsWords(parseDevRepo(devRepoText()));
  const check = (path: string, development: boolean): string => {
    const findings = new Findings(development ? words : undefined);
    findings.checkFile({ path, lines: [1, 2, 3] }, lines, proseByLine(path, lines));
    return findings.write().text;
  };
  for (const development of [false, true]) {
    for (const path of ["Cargo.toml", "crates/core/clippy.toml", ".github/workflows/ci.yml"]) {
      const printed = check(path, development);
      assert.match(printed, /config-ja/u, path);
      assert.match(printed, /^1 violation\(s\)/mu, path);
    }
    for (const path of ["crates/eye-lab/Cargo.toml", "crates/core/src/a.rs"]) {
      assert.doesNotMatch(check(path, development), /config-ja/u, path);
    }
  }
  // 開発だけの置き場は、開発のリポジトリの目印が名指す。
  assert.doesNotMatch(check(`${INTERNAL}loop.yml`, true), /config-ja/u);
  assert.match(check(`${INTERNAL}loop.yml`, false), /config-ja/u);
});

await test("yaml comments are read and strings are not", () => {
  const prose = proseByLine("a.yaml", [
    "# 1 枚",
    "a: 1 # 1 枚",
    'b: "# 1 枚"',
    "c: '# 1 枚'",
    "d: 'it''s # 1 枚'",
    "e: a#b",
    "f: a#1 枚",
  ]);
  assert.deepEqual(commentKinds(prose, 1), ["space"]);
  assert.deepEqual(commentKinds(prose, 2), ["space"]);
  for (let number = 3; number <= 7; number += 1) {
    assert.deepEqual(commentKinds(prose, number), [], `${number}`);
  }
});

await test("a quote in the middle of a scalar is an ordinary character", () => {
  const prose = proseByLine("a.yaml", ["name: it's fine # 1 枚"]);
  assert.deepEqual(commentKinds(prose, 1), ["space"]);
});

await test("markdown code fences are skipped", () => {
  const prose = proseByLine("a.md", ["文 1 枚", "```rust", "// 1 枚", "```", "文 2 枚"]);
  assert.deepEqual([...prose.keys()], [1, 5]);
});

await test("copy sections are recognized", () => {
  assert.notEqual(copyBody(" 《文面:10161110》『名前』 3コスト 2/2"), undefined);
  assert.notEqual(copyBody(" ｜続きの行 1 枚。"), undefined);
  assert.notEqual(copyBody("* 《文面:10161110》"), undefined);
  assert.equal(copyBody(" 続きの行 1 枚。"), undefined);

  const prose = new Map<number, string>([
    [4, " 《文面:10161110》"],
    [5, " ｜続き"],
    [6, " ｜続き"],
  ]);
  assert.equal(continuationIsMarked(prose, 5), true);
  assert.equal(continuationIsMarked(prose, 6), true);
  assert.equal(continuationIsMarked(prose, 4), false);
});

await test("scope of files", () => {
  assert.equal(inScope("crates/core/src/lib.rs"), true);
  assert.equal(inScope("crates/eye-lab/src/main.rs"), true);
  assert.equal(inScope("tools/worktree/pytest.ps1"), true);
  assert.equal(inScope("Cargo.toml"), true);
  assert.equal(inScope("pnpm-workspace.yaml"), true);
  assert.equal(inScope(".github/ci.yml"), true);
  assert.equal(inScope("clippy.toml"), true);
  assert.equal(inScope("ward/npm-deps.ts"), true);
  assert.equal(inScope(["docs", "sample.md"].join("/")), true);
  assert.equal(inScope(["dev", "guides", "sample.md"].join("/")), true);
  assert.equal(inScope("README.md"), true);
  assert.equal(inScope("crates/kamo/spec.md"), true);
  assert.equal(inScope("crates/kamo/notes.md"), true);
  assert.equal(inScope("vase/eye/notes.md"), false);
  assert.equal(inScope(["dev", "sessions", "sample.md"].join("/")), false);
  assert.equal(inScope(["dev", "sessions", "README.md"].join("/")), false);
  assert.equal(inScope(["dev", "sessions", "sample.ts"].join("/")), false);
  assert.equal(inScope(["dev", "archive", "sample.md"].join("/")), false);
  assert.equal(inScope(["dev", "archive", "sample.rs"].join("/")), false);
  assert.equal(inScope("notes/sample.md"), false);
  assert.equal(inScope("fixtures/decks/sample.json"), false);
});

// 差分の変わった行だけを判定する。
// 差分は、`a.rs`・手引きの見本・セッションの見本（`guide`・`session`）を書き換えた作業ツリーを `git diff --unified=0 --find-renames --no-color` で記録したもの。
await test("the diff of the working tree reports violations and notes", () => {
  const guide = ["dev", "guides", "sample.md"].join("/");
  const session = ["dev", "sessions", "sample.md"].join("/");
  const diff = `diff --git a/a.rs b/a.rs
index ca05282..f7b0951 100644
--- a/a.rs
+++ b/a.rs
@@ -0,0 +1,5 @@
+// 1 枚を引く。
+// 《文面:10000000》『名前』 2コスト 2/2
+// ｜続きの行 1 枚。
+/** 太字は **強調** する。 */
+/// 1つの問題。
diff --git a/${guide} b/${guide}
index f5be6e9..c6fec58 100644
--- a/${guide}
+++ b/${guide}
@@ -1 +1,5 @@
-文
+1 枚を引く。
+\`\`\`
+1 枚
+\`\`\`
+**強調**
diff --git a/${session} b/${session}
index f5be6e9..d810207 100644
--- a/${session}
+++ b/${session}
@@ -1 +1 @@
-文
+1 枚を引く。
`;
  const a = `// 1 枚を引く。
// 《文面:10000000》『名前』 2コスト 2/2
// ｜続きの行 1 枚。
/** 太字は **強調** する。 */
/// 1つの問題。
fn a() {}
`;
  const md = "1 枚を引く。\n```\n1 枚\n```\n**強調**\n";
  const { code, printed } = checkChanges(diff, [
    ["a.rs", a],
    [guide, md],
  ]);
  assert.equal(code, 1, printed);
  assert.ok(printed.includes("a.rs:1"), printed);
  assert.ok(printed.includes("a.rs:4"), printed);
  assert.ok(printed.includes("sample.md:1"), printed);
  assert.ok(!printed.includes("a.rs:2"), printed);
  assert.ok(!printed.includes("a.rs:3"), printed);
  assert.ok(!printed.includes("sessions"), printed);
  assert.ok(printed.includes("3 violation(s), 1 warning(s)"), printed);
});

// 足された行の番号を、ファイルごとに差分の順で読む。行を消しただけのファイルと、消したファイルは並べない。
// 差分は、`a.rs` のコメントを書き換えて空行を足し、`b.rs` のコメントの行を消し、`gone.rs` を消して記録したもの。
await test("the changed lines are read from the hunks", () => {
  const diff = `diff --git a/a.rs b/a.rs
index 8408793..e8ee481 100644
--- a/a.rs
+++ b/a.rs
@@ -2 +2,2 @@ fn f() {
-    // 古い説明
+    // 新しい説明
+
@@ -6 +7 @@ fn f() {
-// 古い注。
+// 新しい注。
diff --git a/b.rs b/b.rs
index 2797203..83021ca 100644
--- a/b.rs
+++ b/b.rs
@@ -2 +1,0 @@ fn a() {}
-// 古い
diff --git a/gone.rs b/gone.rs
deleted file mode 100644
index 3dd43dd..0000000
--- a/gone.rs
+++ /dev/null
@@ -1 +0,0 @@
-fn gone() {}
`;
  const files: ChangedFile[] = parseChangedLines(diff);
  assert.equal(files.length, 1);
  const first = files[0];
  if (first === undefined) {
    throw new Error("the first changed file");
  }
  assert.equal(first.path, "a.rs");
  assert.deepEqual(first.lines, [2, 3, 7]);
});

await test("a changed path with a space drops the tab git puts after it", () => {
  // `git diff --unified=0` が空白を含むパスに付ける形を写した。
  const diff = [
    "diff --git a/probe space.rs b/probe space.rs",
    "new file mode 100644",
    "index 0000000..1111111",
    "--- /dev/null",
    "+++ b/probe space.rs\t",
    "@@ -0,0 +1 @@",
    "+// 1 枚",
    "",
  ].join("\n");
  assert.deepEqual(
    parseChangedLines(diff).map((file) => [file.path, file.lines]),
    [["probe space.rs", [1]]],
  );
});

await test("the diff starts at the fork point of the base and the head", () => {
  assert.equal(forkPoint("main", 0, "cef4d120fa058\n"), "cef4d120fa058");
  // 共通の祖先が無い（終了コード1、出力なし）ときと、出力が空のときは `base` そのもの。
  assert.equal(forkPoint("main", 1, ""), "main");
  assert.equal(forkPoint("main", 0, "\n"), "main");
});

await test("a continuation line without a marker is a violation", () => {
  const { code, printed } = checkLines(
    "a.rs",
    [1, 2, 3],
    `// ｜印の無い続きの行。
// 《文面:10000000》『名前』 2コスト 2/2
// ｜印のある続きの行。
fn a() {}
`,
  );
  assert.equal(code, 1, printed);
  assert.ok(printed.includes("a.rs:1"), printed);
  assert.ok(printed.includes("copy"), printed);
  assert.ok(!printed.includes("a.rs:3"), printed);
});

await test("only notes leave the exit code at zero", () => {
  const { code, printed } = checkLines("a.rs", [1], "// 1つの問題。\nfn a() {}\n");
  assert.equal(code, 0, printed);
  assert.ok(printed.includes("WARNING"), printed);
  assert.ok(printed.includes("0 violation(s), 1 warning(s)"), printed);
});

await test("a missing file is skipped and any other read failure names the path", async () => {
  assert.equal(await readWorktree(import.meta.dirname, "no-such-file.ts"), undefined);
  // 存在するがファイルとして開けないパスにディレクトリを使う。
  await assert.rejects(readWorktree(import.meta.dirname, "."), /cannot read \./u);
});

await test("notes are only counted when the check is over every file", () => {
  const findings = new Findings();
  const lines = ["// 1 枚と1つの問題。"];
  findings.checkFile({ path: "a.rs", lines: [1] }, lines, proseByLine("a.rs", lines));
  const listed = findings.write(true);
  assert.equal(listed.code, 1);
  assert.ok(listed.text.includes("WARNING"), listed.text);
  const counted = findings.write(false);
  assert.equal(counted.code, 1);
  assert.ok(!counted.text.includes("WARNING"), counted.text);
  assert.ok(counted.text.endsWith("1 violation(s), 1 warning(s)\n"), counted.text);
});

await test("typescript comments are read outside strings and templates", () => {
  const text = `const a = "// 1 枚を引く。";
const b = \`// 2 枚を引く。\${ \`// 3 枚\` }\`;
/* 4 枚を引く。 */
// 5 枚を引く。
const re = /\\/\\/ 6 枚/;
`;
  const prose = proseByLine("ward/sample.ts", text.split("\n"));
  assert.equal(prose.get(1), undefined);
  assert.equal(prose.get(2), undefined);
  assert.ok(textOn(prose, 3).includes("4 枚"));
  assert.ok(textOn(prose, 4).includes("5 枚"));
  assert.equal(prose.get(5), undefined);
});

await test("a typescript block comment spans lines", () => {
  const text = "/* 1 枚\n   2 枚 */\nconst x = 1; // 3 枚\n";
  const prose = proseByLine("ward/sample.ts", text.split("\n"));
  assert.ok(textOn(prose, 1).includes("1 枚"));
  assert.ok(textOn(prose, 2).includes("2 枚"));
  assert.ok(textOn(prose, 3).includes("3 枚"));
});

// --- 文字の集合・対象のファイル・引数の境目 -------------------------------

await test("a full-width number is not a token", () => {
  // 決まりが言う数字は半角の `0-9` だけ。全角の `１` は字句として読まない。
  assert.deepEqual(kinds("１ 枚を引く。"), []);
});

await test("a full-width space between a number and Japanese is a violation", () => {
  assert.deepEqual(kinds("1\u3000枚のカードを引く。"), ["space"]);
});

await test("trimming and masks use the unicode white space set", () => {
  // `U+FEFF` は White_Space ではないので、太字の内側の空白として扱わない。
  assert.deepEqual(kinds("**\uFEFF強調**"), ["bold"]);
  // `U+0085` は White_Space なので、太字の内側の空白として扱う。
  assert.deepEqual(kinds("**\u0085強調**"), []);
  // 行頭の `U+0085` は markdown のフェンスの前の空白として落とす。
  assert.deepEqual(
    [...proseByLine("a.md", ["\u0085```", "// 1 枚", "```", "文 2 枚"]).keys()],
    [4],
  );
  // `U+FEFF` は空白ではないので、フェンスにならない。
  assert.deepEqual([...proseByLine("a.md", ["\uFEFF```", "文 2 枚"]).keys()], [1, 2]);
});

await test("a snippet counts the characters of a surrogate pair", () => {
  // 絵文字と拡張の漢字（`U+20B9F`）は、どちらもUTF-16でサロゲートの組になる。
  for (const wide of ["😀", "𠮟"]) {
    const text = `**${wide.repeat(60)}強調**`;
    const hit = checkLine(charsOf(text), true, false)[0];
    if (hit === undefined) {
      throw new Error("the bold hit");
    }
    assert.equal(hit.kind, "bold");
    // 60文字を超えるので59文字で切る。組を途中で切らない。
    assert.equal(hit.hit, `**${wide.repeat(57)}…`);
  }
});

await test("new files are read only in the working tree", () => {
  const files: ChangedFile[] = [{ path: "crates/core/src/lib.rs", lines: [1] }];
  const doc = ["docs", "new.md"].join("/");
  const untracked = ["ward/new.ts", "notes.txt", doc, "crates/core/src/lib.rs"];
  assert.deepEqual(newFiles(files, untracked, undefined), ["ward/new.ts", doc]);
  assert.deepEqual(newFiles(files, untracked, "HEAD"), []);
});

// --- 行の幅 ---------------------------------------------------------------

/** コメントの印と、印の後ろの空白1つを除いた本文を、行の順につないだもの。 */
function commentBodies(path: string, lines: readonly string[]): string {
  const prose = proseByLine(path, lines);
  const bodies: string[] = [];
  for (let number = 1; number <= lines.length; number += 1) {
    const text = prose.get(number);
    if (text === undefined) {
      continue;
    }
    bodies.push(text.startsWith(" ") ? text.slice(1) : text);
  }
  return bodies.join("");
}

await test("a wide comment line is a violation with its width and sentences", () => {
  const line = `// あ${"a".repeat(141)}。b。`;
  assert.equal(displayWidth(line), 151);
  const { code, printed } = checkLines("a.rs", [1], `${line}\nfn a() {}\n`);
  assert.equal(code, 1, printed);
  assert.ok(printed.includes("width-150"), printed);
  assert.ok(printed.includes("151桁 2文"), printed);
});

await test("a 150-column line with two sentences is not a violation", () => {
  const line = `// あ${"a".repeat(140)}。b。`;
  assert.equal(displayWidth(line), 150);
  const { code } = checkLines("a.rs", [1], `${line}\nfn a() {}\n`);
  assert.equal(code, 0);
});

await test("the width of a comment line includes the code and the indentation", () => {
  const indented = `${" ".repeat(100)}// あ${"a".repeat(41)}。b。`;
  assert.equal(displayWidth(indented), 151);
  const first = checkLines("a.rs", [1], `${indented}\nfn a() {}\n`);
  assert.equal(first.code, 1, first.printed);
  assert.ok(first.printed.includes("width-150"), first.printed);

  const trailing = `fn f() {} // あ${"a".repeat(141)}。b。`;
  const second = checkLines("a.rs", [1], `${trailing}\n`);
  assert.equal(second.code, 1, second.printed);
  assert.ok(second.printed.includes("width-150"), second.printed);
});

await test("a line of 201 columns with one sentence is a violation", () => {
  const line = `// あ${"a".repeat(193)}。`;
  assert.equal(displayWidth(line), 200);
  const first = checkLines("a.rs", [1], `${line}\n`);
  assert.equal(first.code, 0, first.printed);

  const longer = `// あ${"a".repeat(194)}。`;
  assert.equal(displayWidth(longer), 201);
  const second = checkLines("a.rs", [1], `${longer}\n`);
  assert.equal(second.code, 1, second.printed);
  assert.ok(second.printed.includes("width-200"), second.printed);
  assert.ok(second.printed.includes("201桁 1文"), second.printed);
});

await test("a url skips the 200-column check but not the 150-column check", () => {
  const url = `// あhttps://example.invalid/${"a".repeat(169)}。`;
  assert.equal(displayWidth(url), 200);
  assert.equal(checkLines("a.rs", [1], `${url}\n`).code, 0);

  const longer = `// あhttps://example.invalid/${"a".repeat(170)}。`;
  assert.equal(displayWidth(longer), 201);
  assert.equal(checkLines("a.rs", [1], `${longer}\n`).code, 0);

  const two = `// あhttps://example.invalid/${"a".repeat(134)}。b。`;
  assert.equal(displayWidth(two), 168);
  const { code, printed } = checkLines("a.rs", [1], `${two}\n`);
  assert.equal(code, 1, printed);
  assert.ok(printed.includes("width-150"), printed);
});

await test("a wide comment line without Japanese is a violation", () => {
  const line = `// ${"a".repeat(199)}`;
  assert.equal(displayWidth(line), 202);
  const { code, printed } = checkLines("a.rs", [1], `${line}\n`);
  assert.equal(code, 1, printed);
  assert.ok(printed.includes("width-200"), printed);
});

await test("the fixer reports a wide comment line without Japanese", () => {
  const before = `// ${"a".repeat(199)}`;
  const result = fixWidthLines("a.rs", [before]);
  assert.deepEqual(result.lines, [before]);
  assert.deepEqual(result.unfixable, [{ line: 1, kind: "width-200", width: 202, sentences: 1 }]);
});

await test("a document and a copy section are not measured", () => {
  const wide = `# ${"あ".repeat(100)}。b。`;
  assert.ok(displayWidth(wide) > 200);
  assert.equal(checkLines("README.md", [1], `${wide}\n`).code, 0);

  const copy = `// 《文面:10000000》${"あ".repeat(100)}。b。`;
  const { code, printed } = checkLines("a.rs", [1], `${copy}\n`);
  assert.equal(code, 0, printed);
});

await test("the fixer splits a wide line at the sentence ends and keeps the characters", () => {
  const before = `// ${"あ".repeat(50)}。${"い".repeat(50)}。`;
  const result = fixWidthLines("a.rs", [before]);
  assert.equal(result.unfixable.length, 0);
  assert.equal(result.lines.length, 2);
  assert.equal(commentBodies("a.rs", result.lines), commentBodies("a.rs", [before]));
  assert.equal(result.lines[0]?.endsWith("。"), true, String(result.lines[0]));
  for (const line of result.lines) {
    assert.ok(displayWidth(line) <= 150, String(displayWidth(line)));
  }
});

await test("the fixer keeps the marker and the indentation", () => {
  const cases: readonly (readonly [string, string, string])[] = [
    ["a.rs", "    /// ", "    /// "],
    ["a.rs", "\t//! ", "\t//! "],
    ["a.toml", "  # ", "  # "],
  ];
  for (const [path, head, continuation] of cases) {
    const before = `${head}${"あ".repeat(80)}。${"い".repeat(80)}。`;
    const result = fixWidthLines(path, [before]);
    assert.equal(result.unfixable.length, 0);
    assert.equal(result.lines.length, 2);
    assert.equal(result.lines[0]?.startsWith(head), true, String(result.lines[0]));
    assert.equal(result.lines[1]?.startsWith(continuation), true, String(result.lines[1]));
    assert.equal(commentBodies(path, result.lines), commentBodies(path, [before]));
  }
});

await test("the fixer indents a continuation of a doc list item", () => {
  const before = `//! - ${"あ".repeat(80)}。${"い".repeat(80)}。`;
  const result = fixWidthLines("a.rs", [before]);
  assert.deepEqual(result.unfixable, []);
  assert.equal(result.lines.length, 2);
  assert.equal(result.lines[0]?.startsWith("//! - "), true, String(result.lines[0]));
  assert.equal(result.lines[1]?.startsWith("//!   "), true, String(result.lines[1]));
  assert.equal(markerlessBodies("a.rs", result.lines), markerlessBodies("a.rs", [before]));
});

await test("the fixer indents a continuation of a list item in a line comment", () => {
  const cases: readonly (readonly [string, string, string])[] = [
    ["a.rs", "// - ", "//   "],
    ["a.toml", "# 1. ", "#    "],
  ];
  for (const [path, head, continuation] of cases) {
    const before = `${head}${"あ".repeat(80)}。${"い".repeat(80)}。`;
    const result = fixWidthLines(path, [before]);
    assert.deepEqual(result.unfixable, []);
    assert.equal(result.lines.length, 2);
    assert.equal(result.lines[1]?.startsWith(continuation), true, String(result.lines[1]));
    assert.equal(markerlessBodies(path, result.lines), markerlessBodies(path, [before]));
  }
});

await test("the fixer keeps the indentation after a doc marker", () => {
  const before = `//!   ${"あ".repeat(80)}。${"い".repeat(80)}。`;
  const result = fixWidthLines("a.rs", [before]);
  assert.equal(result.lines.length, 2);
  assert.equal(result.lines[0]?.startsWith("//!   "), true, String(result.lines[0]));
  assert.equal(result.lines[1]?.startsWith("//!   "), true, String(result.lines[1]));
});

await test("the fixer splits a trailing comment in place", () => {
  const before = `fn f() {} // ${"あ".repeat(80)}。${"い".repeat(80)}。`;
  const result = fixWidthLines("a.rs", [before]);
  assert.equal(result.unfixable.length, 0);
  assert.equal(result.lines.length, 2);
  assert.equal(result.lines[0]?.startsWith("fn f() {} // "), true, String(result.lines[0]));
  assert.equal(result.lines[1]?.startsWith("// "), true, String(result.lines[1]));
  assert.equal(commentBodies("a.rs", result.lines), commentBodies("a.rs", [before]));
});

await test("the fixer reads a python comment with its hash", () => {
  const text = `x = 1  # ${"あ".repeat(80)}。${"い".repeat(80)}。`;
  const prose = new Map<number, string>([[1, `# ${"あ".repeat(80)}。${"い".repeat(80)}。`]]);
  const lines = splitWidthLines("a.py", [text], prose);
  assert.equal(lines.length, 2);
  assert.equal(lines[0]?.startsWith("x = 1  # "), true, String(lines[0]));
  assert.equal(lines[1]?.startsWith("# "), true, String(lines[1]));
});

await test("the fixer is idempotent", () => {
  const lines = [
    `// ${"あ".repeat(50)}。${"い".repeat(50)}。${"う".repeat(50)}。`,
    `fn f() {} // ${"え".repeat(80)}。${"お".repeat(80)}。`,
  ];
  const once = fixWidthLines("a.rs", lines);
  const twice = fixWidthLines("a.rs", once.lines);
  assert.deepEqual(twice.lines, once.lines);
  assert.deepEqual(twice.unfixable, once.unfixable);
});

await test("the fixer does not split inside a quote, parentheses or a code span", () => {
  const quoted = `// 「${"あ".repeat(40)}。${"い".repeat(40)}。」`;
  const parenthesized = `// （${"あ".repeat(40)}。${"い".repeat(40)}。）`;
  const code = `// \`${"あ".repeat(40)}。${"い".repeat(40)}。\``;
  for (const line of [quoted, parenthesized, code]) {
    assert.ok(displayWidth(line) > 150, String(displayWidth(line)));
    assert.ok(displayWidth(line) <= 200, String(displayWidth(line)));
    const result = fixWidthLines("a.rs", [line]);
    assert.deepEqual(result.lines, [line]);
    assert.deepEqual(result.unfixable, []);
  }
});

/** ブロックコメントの `*` を含めて、印と字下げと空白1つを除いた本文を、行の順につないだもの。 */
function markerlessBodies(path: string, lines: readonly string[]): string {
  const prose = proseByLine(path, lines);
  const bodies: string[] = [];
  for (let number = 1; number <= lines.length; number += 1) {
    let text = prose.get(number);
    if (text === undefined) {
      continue;
    }
    text = text.replace(/^[ \t]*(?:\/\*\*?|\*|\/\/!?|\/\/|#)/u, "");
    bodies.push(text.replace(/^[ \t]+/u, ""));
  }
  return bodies.join("");
}

await test("the fixer continues a jsdoc line with a star", () => {
  const before = ` * ${"あ".repeat(80)}。${"い".repeat(80)}。`;
  const result = fixWidthLines("a.ts", ["/**", before, " */"]);
  assert.deepEqual(result.unfixable, []);
  assert.equal(result.lines.length, 4);
  assert.equal(result.lines[0], "/**");
  assert.equal(result.lines[1]?.startsWith(" * "), true, String(result.lines[1]));
  assert.equal(result.lines[3], " */");
  assert.equal(
    markerlessBodies("a.ts", result.lines),
    markerlessBodies("a.ts", ["/**", before, " */"]),
  );
});

await test("the fixer keeps the first sentence on the open line of a block comment", () => {
  const before = `/** ${"あ".repeat(80)}。${"い".repeat(80)}。`;
  const result = fixWidthLines("a.ts", [before]);
  assert.deepEqual(result.unfixable, []);
  assert.equal(result.lines.length, 2);
  assert.equal(result.lines[0]?.startsWith("/** "), true, String(result.lines[0]));
  assert.equal(result.lines[1]?.startsWith(" * "), true, String(result.lines[1]));
  assert.equal(markerlessBodies("a.ts", result.lines), markerlessBodies("a.ts", [before]));
});

await test("the fixer leaves a single sentence wider than 200 columns and reports it", () => {
  const before = `// ${"あ".repeat(120)}。`;
  const result = fixWidthLines("a.rs", [before]);
  assert.deepEqual(result.lines, [before]);
  assert.deepEqual(result.unfixable, [{ line: 1, kind: "width-200", width: 245, sentences: 1 }]);
});

await test("the fixer closes a block comment on the last line", () => {
  const before = `/* ${"あ".repeat(80)}。${"い".repeat(80)}。 */`;
  const result = fixWidthLines("a.rs", [before]);
  assert.deepEqual(result.unfixable, []);
  assert.equal(result.lines.length, 2);
  const first = result.lines[0] ?? "";
  const last = result.lines[1] ?? "";
  assert.equal(first.startsWith("/* "), true, first);
  assert.equal(last.startsWith(" * "), true, last);
  assert.equal(last.endsWith(" */"), true, last);
  assert.equal(markerlessBodies("a.rs", result.lines), markerlessBodies("a.rs", [before]));
});

await test("the fixer splits a single-line jsdoc comment and keeps the close", () => {
  const before = `/** ${"あ".repeat(80)}。${"い".repeat(80)}。 */`;
  const result = fixWidthLines("a.ts", [before]);
  assert.deepEqual(result.unfixable, []);
  assert.equal(result.lines.length, 2);
  const first = result.lines[0] ?? "";
  const last = result.lines[1] ?? "";
  assert.equal(first.startsWith("/** "), true, first);
  assert.equal(last.startsWith(" * "), true, last);
  assert.equal(last.endsWith(" */"), true, last);
  assert.equal(markerlessBodies("a.ts", result.lines), markerlessBodies("a.ts", [before]));
});

await test("the fixer leaves a document and a copy section unchanged", () => {
  const document = `# ${"あ".repeat(100)}。b。`;
  assert.deepEqual(fixWidthLines("README.md", [document]).lines, [document]);

  const copy = `// 《文面:10000000》${"あ".repeat(100)}。b。`;
  assert.deepEqual(fixWidthLines("a.rs", [copy]).lines, [copy]);
  const continuation = `// ｜${"あ".repeat(100)}。b。`;
  assert.deepEqual(fixWidthLines("a.rs", [continuation]).lines, [continuation]);
});

await test("a wrong argument exits with 2", async () => {
  const original = console.error;
  console.error = () => {};
  try {
    assert.equal(await run(".", ["--unknown"]), 2);
    assert.equal(await run(".", ["--all"]), 2);
    assert.equal(await run(".", ["main", "HEAD", "extra"]), 2);
  } finally {
    console.error = original;
  }
});
