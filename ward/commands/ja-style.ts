// `pnpm ward ja-style`：差分に入った日本語の文体を機械的に検査する。
//
// `pnpm ward ja-style <base> [<head>]`。
// 差分の始まりは `<base>` と `<head>`（言わなければ `HEAD`）の分岐点、終わりは `<head>`（言わなければ作業ツリーと索引）。
// `<base>` が分岐点より先へ進んでいても、`<base>` の側だけで直した行は見ない。
// 分岐点から足された・変わった行のうち、日本語を含むものだけを見る（行の幅は日本語の有無によらず見る）。
//
// - `.rs`・`.py`・`.ps1`（`.psm1`・`.psd1` も同じ書き方）：コメントと Python の docstring。
//   文字列リテラルの中はコメントとして読まない。複数行の生文字列も読む。
// - `.ts`：`//` と `/* */`。文字列とテンプレートのリテラル（`${}` の入れ子も）の中はコメントとして読まない。
//   正規表現リテラルの始まりは直前の字から推し量る（除算と紛れうる所は、その制限のまま）。
// - `.toml`・`.yaml`・`.yml`：`#` から行末まで。文字列の中の `#` はコメントとして読まない。
//   toml では基本・リテラル・複数行の文字列を読み、yaml では引用を読む。yaml の `#` は、行頭か空白の直後のときだけコメントの始まりになる。
// - `.md`：先頭のディレクトリが `dev`（`sessions` を除く）・`docs`・`crates` のものと、README。
//   crate の中の文書は、言語仕様のように正の文書になりうるので、置いたときに漏れないよう全部を見る。
//   フェンスのコードブロックの中は除く。
// - 公式の文面を写した区画（`《文面:…》` の行と、続く `｜` の行）は、文体の判定をしない。
//   印の無い `｜` の行は違反にする。
// - バッククォートの中は引用された字句なので、どの判定もしない。
// - `<head>` を渡さないときは、追跡していない新しいファイルも全部の行が足された行として見る。
// - 行の幅は、コメントの行すべてで、物理的な行（コメントの印・字下げ・同じ行のコードも含む）で測る。全角は2桁、ほかは1桁、タブは4桁。
//   150桁以下の行は何文あってもよく、150桁を超える行は1文だけ、どの行も200桁を超えない。
//   `.md`・公式の文面の写し・URLを含む行の200桁は見ない。
//
// `pnpm ward ja-style --fix-width [<file>…]`：幅の決まりに反したコメントの行を、文の切れ目で改行する。
// ファイルを渡さなければ、追跡していて ja-style が見るファイルを全部直す。直せなかった行は残して報告する。
//
// 違反が1つでもあれば終了コード1。注意は数を出すだけで、終了コードに影響しない。
import { readFile, writeFile } from "node:fs/promises";
import { isAbsolute, join, relative, resolve, sep } from "node:path";
import { parseArgs } from "node:util";

import type { Prose } from "../lib/ja-style-read.ts";
import {
  charsOf,
  findFrom,
  isSpaceOrTab,
  isWhiteSpace,
  markdownProse,
  powershellProse,
  rustProse,
  splitWhitespace,
  tomlProse,
  trimWhitespace,
  typescriptProse,
  yamlProse,
} from "../lib/ja-style-read.ts";
import { sentenceBreakPositions, displayWidth, widthFinding } from "../lib/ja-style-width.ts";
import { describeError, isRecord } from "../lib/json.ts";
import { runProcess } from "../lib/process.ts";

const RUST: readonly string[] = ["rs"];
const PYTHON: readonly string[] = ["py"];
const POWERSHELL: readonly string[] = ["ps1", "psm1", "psd1"];
const TYPESCRIPT: readonly string[] = ["ts"];
const TOML: readonly string[] = ["toml"];
const YAML: readonly string[] = ["yaml", "yml"];
const MARKDOWN: readonly string[] = ["md"];

/** 文書として見る `.md` の先頭のディレクトリ。`dev` の下の `sessions` は作業の記録なので除く。 */
const DOC_ROOTS: readonly string[] = ["dev", "docs", "crates"];

/** 使わない語。文体の決まりが禁じる語の一覧。 */
const BANNED_WORDS: readonly string[] = ["指紋", "大域", "トライブ", "台本"];

/**
 * 注意にする語（終了コードに影響しない）。
 * `1つ` は数が要点のときだけ使う。古い実装との比較になりうる語は、経緯を書かない決まりに反しうる。
 */
const HISTORY_WORDS: readonly string[] = ["昔", "以前は", "以前の", "前と同じ", "従来", "かつて"];

/**
 * 経緯の語の直前に漢字が来ても、経緯の語として当てる語。
 *
 * `以前は`・`以前の` は `第6弾以前の`・`発売日以前は` のように漢字の名詞に直接続く。
 */
const NOTED_AFTER_KANJI: readonly string[] = ["以前は", "以前の"];

/**
 * `前と同じ` の `前` が末尾になる語。この語の末尾なら当てない。
 *
 * これ以外の漢字の後ろでは当てる（`以前`・`一年前`・`変更前` のような経緯を表す書き方を残す）。
 */
const WORDS_ENDING_IN_BEFORE: readonly string[] = ["名前", "直前", "午前", "手前"];

/** コードスパンを置き換える字。空白でも字句の文字でもないので、空白の判定を分断する。 */
const MASK = "\u0000";

/** 違反・注意の1件。`position` は行の中の文字（コードポイント）の位置。 */
export interface Hit {
  readonly position: number;
  readonly kind: string;
  readonly hit: string;
}

/** 1行分の違反・注意。 */
interface Finding {
  readonly path: string;
  readonly line: number;
  readonly kind: string;
  readonly hit: string;
}

/** 足された・変わった行を持つファイル。`lines` は `head` の側の行番号（1から）。 */
export interface ChangedFile {
  readonly path: string;
  /** 足された・変わった行の行番号（1から）。差分の順を保つ。 */
  readonly lines: number[];
}

// --- 差分 -------------------------------------------------------------------

/** 差分の起点。`base` と `head`（無ければ `HEAD`）の分岐点。決まらなければ `base` をそのまま使う。 */
async function diffBase(root: string, base: string, head: string | undefined): Promise<string> {
  const result = await gitTry(root, ["merge-base", base, head ?? "HEAD"]);
  if (result === undefined) {
    return base;
  }
  return forkPoint(base, result.code, decode(result.stdout));
}

/** `git merge-base` の終了コードと標準出力から、差分の起点を選ぶ。決まらなければ `base`。 */
export function forkPoint(base: string, code: number, stdout: string): string {
  const point = trimWhitespace(stdout);
  return code === 0 && point !== "" ? point : base;
}

/** `git diff --unified=0` の出力から、足された・変わった行を持つファイルとその行番号を読む。 */
export function parseChangedLines(text: string): ChangedFile[] {
  const result: ChangedFile[] = [];
  let current: number | undefined = undefined;
  let number = 0;
  let inHunk = false;
  for (const line of text.split("\n")) {
    if (inHunk) {
      if (line.startsWith("+")) {
        if (current !== undefined) {
          const file = result[current];
          if (file !== undefined) {
            file.lines.push(number);
          }
        }
        number += 1;
        continue;
      }
      if (line.startsWith("-") || line.startsWith("\\")) {
        continue;
      }
      inHunk = false;
    }
    if (line.startsWith("diff --git ")) {
      current = undefined;
    } else if (line.startsWith("+++ ")) {
      // 空白を含むパスは、git が後ろにタブを付ける。
      const target = line.slice(4).replace(/\t$/u, "");
      if (target.startsWith("b/")) {
        result.push({ path: target.slice(2), lines: [] });
        current = result.length - 1;
      } else {
        current = undefined;
      }
    } else if (line.startsWith("@@ ")) {
      const start = hunkStart(line);
      if (start === undefined) {
        inHunk = false;
      } else {
        number = start;
        inHunk = true;
      }
    }
  }
  return result.filter((file) => file.lines.length > 0);
}

/** `@@ -a,b +c,d @@` の `c`。 */
function hunkStart(line: string): number | undefined {
  if (!line.startsWith("@@ -")) {
    return undefined;
  }
  const rest = line.slice(4);
  const plus = rest.indexOf(" +");
  if (plus < 0) {
    return undefined;
  }
  let end = plus + 2;
  while (end < rest.length && isAsciiDigit(rest[end] ?? "")) {
    end += 1;
  }
  const digits = rest.slice(plus + 2, end);
  if (digits === "") {
    return undefined;
  }
  return Number(digits);
}

/** 検査するファイルか。 */
export function inScope(path: string): boolean {
  const extension = suffix(path);
  if (
    inList(extension, RUST) ||
    inList(extension, PYTHON) ||
    inList(extension, POWERSHELL) ||
    inList(extension, TYPESCRIPT) ||
    inList(extension, TOML) ||
    inList(extension, YAML)
  ) {
    return true;
  }
  if (!inList(extension, MARKDOWN)) {
    return false;
  }
  const parts = path.split("/");
  const name = parts[parts.length - 1] ?? "";
  if (name.toLowerCase().startsWith("readme")) {
    return true;
  }
  const first = parts[0] ?? "";
  if (!DOC_ROOTS.includes(first)) {
    return false;
  }
  return !(first === "dev" && parts.length > 2 && parts[1] === "sessions");
}

function isMarkdown(path: string): boolean {
  return inList(suffix(path), MARKDOWN);
}

/** パスの拡張子（小文字、`.` を含まない）。 */
function suffix(path: string): string {
  const slash = path.lastIndexOf("/");
  const name = slash < 0 ? path : path.slice(slash + 1);
  const dot = name.lastIndexOf(".");
  return dot <= 0 ? "" : name.slice(dot + 1).toLowerCase();
}

function inList(value: string, list: readonly string[]): boolean {
  return list.includes(value);
}

// --- ファイルの中身 ---------------------------------------------------------

/** ファイルのバイトをUTF-8の文字列として読む。BOMを落とし、改行をLFにそろえる。 */
function decode(bytes: Buffer): string {
  let text = bytes.toString("utf8");
  if (text.startsWith("\uFEFF")) {
    text = text.slice(1);
  }
  return text.replaceAll("\r\n", "\n");
}

/** 作業ツリーのファイルの中身。読めなければ `undefined`。 */
async function readWorktree(root: string, path: string): Promise<string | undefined> {
  try {
    return decode(await readFile(join(root, path)));
  } catch {
    return undefined;
  }
}

/** `head` の側の中身を `git cat-file --batch` 1つでまとめて読む。無いファイルは含めない。 */
async function readAtHead(
  root: string,
  head: string,
  paths: readonly string[],
): Promise<Map<string, string>> {
  const out = new Map<string, string>();
  if (paths.length === 0) {
    return out;
  }
  const input = `${paths.map((path) => `${head}:${path}`).join("\n")}\n`;
  let result;
  try {
    result = await runProcess(
      "git",
      ["-C", root, "-c", "core.quotePath=false", "cat-file", "--batch"],
      root,
      {
        input,
      },
    );
  } catch (error) {
    throw new Error(`cannot run git: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`git cat-file --batch failed: ${result.stderr.toString("utf8").trim()}`);
  }
  const bytes = result.stdout;
  let offset = 0;
  for (const path of paths) {
    const newline = bytes.indexOf(0x0a, offset);
    if (newline < 0) {
      throw new Error(`git cat-file --batch ended before ${path}`);
    }
    const header = bytes.subarray(offset, newline).toString("utf8");
    offset = newline + 1;
    if (header.endsWith(" missing")) {
      continue;
    }
    const fields = header.split(" ");
    const size = Number(fields[2] ?? "");
    if (!Number.isInteger(size) || size < 0 || offset + size > bytes.length) {
      throw new Error(
        `cannot read the git cat-file --batch output for ${path}: ${JSON.stringify(header)}`,
      );
    }
    out.set(path, decode(bytes.subarray(offset, offset + size)));
    offset += size;
    if (bytes[offset] === 0x0a) {
      offset += 1;
    }
  }
  return out;
}

/** ファイルの全部の行の番号（1から）。 */
function lineNumbers(content: string): number[] {
  const count = content.split("\n").length;
  const numbers: number[] = [];
  for (let number = 1; number <= count; number += 1) {
    numbers.push(number);
  }
  return numbers;
}

// --- Python -----------------------------------------------------------------

/**
 * コメントの本文と docstring の行を Python から受け取る。
 *
 * 構文木を読まないと docstring の範囲が決まらないので、字句解析と構文解析は Python に任せる。
 * 標準入力は `[[パス, 本文], …]` のJSON、標準出力は `{パス: {行番号: 本文}}` のJSON。
 */
const PYTHON_PROSE = `
import ast, io, json, sys, tokenize
files = json.loads(sys.stdin.buffer.read().decode("utf-8"))
result = {}
for path, text in files:
    src = text.replace("\\r\\n", "\\n")
    lines = src.split("\\n")
    out = {}
    try:
        for token in tokenize.generate_tokens(io.StringIO(src).readline):
            if token.type == tokenize.COMMENT:
                out[token.start[0]] = lines[token.start[0] - 1][token.start[1]:]
    except (tokenize.TokenError, IndentationError, SyntaxError):
        pass
    try:
        tree = ast.parse(src)
    except SyntaxError:
        result[path] = out
        continue
    for node in ast.walk(tree):
        if not isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        body = node.body
        if not body:
            continue
        first = body[0]
        if not (isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant) and isinstance(first.value.value, str)):
            continue
        last = first.end_lineno or first.lineno
        for number in range(first.lineno, last + 1):
            if 1 <= number <= len(lines):
                out[number] = lines[number - 1]
    result[path] = out
sys.stdout.write(json.dumps(result, ensure_ascii=False))
`;

/** 範囲に入る Python のファイルをまとめて1回で読む。 */
async function pythonProse(
  root: string,
  files: readonly { readonly path: string; readonly source: string }[],
): Promise<Map<string, Prose>> {
  const out = new Map<string, Prose>();
  if (files.length === 0) {
    return out;
  }
  // 字句と構文の読みは Python の版で変わるので、ルートの `.python-version` の版で読む。
  // Python を用意するのは uv だけにし、PATH の python や `.venv` を探さない。
  const input = JSON.stringify(files.map((file) => [file.path, file.source]));
  let result;
  try {
    result = await runProcess("uv", ["run", "--no-project", "python", "-c", PYTHON_PROSE], root, {
      input,
      env: { PYTHONUTF8: "1", PYTHONIOENCODING: "utf-8" },
    });
  } catch (error) {
    throw new Error(`cannot run uv: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`uv run python failed: ${result.stderr.toString("utf8").trim()}`);
  }
  return pythonProseOfOutput(result.stdout.toString("utf8"));
}

/** Python の標準出力（`{パス: {行番号: 本文}}` のJSON）を、パスごとのコメント・本文にする。 */
export function pythonProseOfOutput(stdout: string): Map<string, Prose> {
  const text = trimWhitespace(stdout);
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch (error) {
    throw new Error(
      `cannot read the python docstrings from the output ${JSON.stringify(text)}: ${describeError(error)}`,
      { cause: error },
    );
  }
  if (!isRecord(parsed)) {
    throw new Error(`the python docstrings are not an object: ${JSON.stringify(text)}`);
  }
  const out = new Map<string, Prose>();
  for (const [path, value] of Object.entries(parsed)) {
    out.set(path, pythonProseOfValue(value));
  }
  return out;
}

/** Python の出力の値（行番号から本文へ）を読む。 */
function pythonProseOfValue(value: unknown): Prose {
  const prose: Prose = new Map();
  if (!isRecord(value)) {
    return prose;
  }
  for (const [key, body] of Object.entries(value)) {
    if (!/^[0-9]+$/.test(key) || typeof body !== "string") {
      continue;
    }
    prose.set(Number(key), body);
  }
  return prose;
}

// --- コメントと本文の取り出し -----------------------------------------------

function hasJapanese(text: string): boolean {
  return charsOf(text).some(isJapaneseChar);
}

/** 抜き出す部分の文。空白を1つに畳み、60文字を超えたら59文字と `…` にする。 */
function snippet(text: readonly string[], start: number, end: number): string {
  const raw = text.slice(start, end).join("");
  const collapsed = splitWhitespace(raw).join(" ");
  const chars = charsOf(collapsed);
  if (chars.length <= 60) {
    return collapsed;
  }
  return `${chars.slice(0, 59).join("")}…`;
}

/** 行番号（1から）から、その行のコメント・本文への対応。コメントでない行は含まない。 */
export function proseByLine(path: string, lines: readonly string[]): Prose {
  const extension = suffix(path);
  if (inList(extension, RUST)) {
    return rustProse(lines);
  }
  if (inList(extension, POWERSHELL)) {
    return powershellProse(lines);
  }
  if (inList(extension, TYPESCRIPT)) {
    return typescriptProse(lines);
  }
  if (inList(extension, TOML)) {
    return tomlProse(lines);
  }
  if (inList(extension, YAML)) {
    return yamlProse(lines);
  }
  if (inList(extension, MARKDOWN)) {
    return markdownProse(lines);
  }
  return new Map();
}

/** 公式の文面を写した区画の行なら、その本文（行頭の空白と、続く `*` とその後の空白を除く）。 */
export function copyBody(text: string): string | undefined {
  let body = text;
  while (body.startsWith(" ") || body.startsWith("\t")) {
    body = body.slice(1);
  }
  if (body.startsWith("*")) {
    body = body.slice(1);
    while (body.startsWith(" ") || body.startsWith("\t")) {
      body = body.slice(1);
    }
  }
  return body.startsWith("《文面:") || body.startsWith("｜") ? body : undefined;
}

/** `number` 行の `｜` に、直前の印か続きの行があるか。 */
export function continuationIsMarked(prose: Prose, number: number): boolean {
  if (number <= 1) {
    return false;
  }
  const previous = prose.get(number - 1);
  if (previous === undefined) {
    return false;
  }
  const body = copyBody(previous);
  return body !== undefined && (body.startsWith("《文面:") || body.startsWith("｜"));
}

// --- 判定 -------------------------------------------------------------------

/** 1行を判定する。`bold` はコメントの太字を見るか、`heading` は見出しか。 */
export function checkLine(text: readonly string[], bold: boolean, heading: boolean): Hit[] {
  const masked = maskCodeSpans(text);
  const found: Hit[] = [];
  if (!heading) {
    found.push(...spaceHits(text, masked));
  }
  if (bold) {
    found.push(...boldHits(text, masked));
  }
  if (!heading) {
    found.push(...dashHits(text, masked));
  }
  found.push(...parenHits(text, masked));
  found.push(...bannedHits(masked));
  found.sort(compareHits);
  return found;
}

/**
 * 物理的な行の幅の違反。`text` はコメントの印・字下げ・同じ行のコードを含む行そのもの。
 *
 * 幅と文の数を、違反の表示の先頭に添える。
 */
export function widthHits(text: string, prose: string): Hit[] {
  const finding = widthFinding(text, prose);
  if (finding === undefined) {
    return [];
  }
  const chars = charsOf(text);
  return [
    {
      position: 0,
      kind: finding.kind,
      hit: `${finding.width}桁 ${finding.sentences}文 ${snippet(chars, 0, chars.length)}`,
    },
  ];
}

/** 1行の注意。 */
export function noteLine(text: readonly string[]): Hit[] {
  const masked = maskCodeSpans(text);
  const maskedText = masked.join("");
  const found: Hit[] = [];
  for (const match of maskedText.matchAll(COUNT_NOTES)) {
    found.push({
      position: codePointLength(maskedText.slice(0, match.index)),
      kind: "note-count",
      hit: match[0],
    });
  }
  const named = maskCardNames(masked);
  for (const word of HISTORY_WORDS) {
    const needle = charsOf(word);
    let from = 0;
    let position = findFrom(named, from, needle);
    while (position !== undefined) {
      if (!insideWord(named, position, word)) {
        found.push({ position, kind: "note-history", hit: word });
      }
      from = position + needle.length;
      position = findFrom(named, from, needle);
    }
  }
  found.sort(compareHits);
  return found;
}

/**
 * 経緯の語が別の語の一部か。
 *
 * 直前が漢字なら、その語を漢字の語の末尾とみなす。語の先頭がかななら、漢字の語の末尾にはなりえない（`かつて`）。
 * `以前は`・`以前の` は漢字の名詞に直接続くので当てる。
 * `前と同じ` は、`前` を末尾に含む語（`名前`・`直前`・`午前`・`手前`）のときだけ末尾とみなす。
 */
function insideWord(masked: readonly string[], position: number, word: string): boolean {
  if (position === 0 || !isKanji(masked[position - 1] ?? "")) {
    return false;
  }
  if (word === "前と同じ") {
    return endsWithAnyWord(masked, position, WORDS_ENDING_IN_BEFORE);
  }
  const first = charsOf(word)[0] ?? "";
  return isKanji(first) && !NOTED_AFTER_KANJI.includes(word);
}

/** `position` の字で終わる語が `words` にあるか。 */
function endsWithAnyWord(
  chars: readonly string[],
  position: number,
  words: readonly string[],
): boolean {
  return words.some((word) => {
    const letters = charsOf(word);
    return (
      position + 1 >= letters.length &&
      chars.slice(position + 1 - letters.length, position + 1).join("") === word
    );
  });
}

/** バッククォートの中を置き換える。 */
function maskCodeSpans(text: readonly string[]): string[] {
  const chars = [...text];
  const n = text.length;
  let i = 0;
  while (i < n) {
    if (text[i] !== "`") {
      i += 1;
      continue;
    }
    let j = i;
    while (j < n && text[j] === "`") {
      j += 1;
    }
    const width = j - i;
    let k = j;
    let end: number | undefined = undefined;
    while (k < n) {
      if (text[k] !== "`") {
        k += 1;
        continue;
      }
      let m = k;
      while (m < n && text[m] === "`") {
        m += 1;
      }
      if (m - k === width) {
        end = m;
        break;
      }
      k = m;
    }
    if (end === undefined) {
      i = j;
      continue;
    }
    for (let index = i; index < end; index += 1) {
      chars[index] = MASK;
    }
    i = end;
  }
  return chars;
}

/**
 * `『…』` の中を置き換える。二重かぎ括弧はカード名にだけ使うので、中の語は経緯を表さない。
 * 閉じない `『` は行の終わりまでを中とみなす（開いた印の後ろはカード名の続きだから）。
 */
function maskCardNames(text: readonly string[]): string[] {
  const chars = [...text];
  const n = text.length;
  let i = 0;
  while (i < n) {
    if (text[i] !== "『") {
      i += 1;
      continue;
    }
    let end: number | undefined = undefined;
    for (let j = i + 1; j < n; j += 1) {
      if (text[j] === "』") {
        end = j;
        break;
      }
    }
    if (end === undefined) {
      for (let index = i; index < n; index += 1) {
        chars[index] = MASK;
      }
      break;
    }
    for (let index = i; index <= end; index += 1) {
      chars[index] = MASK;
    }
    i = end + 1;
  }
  return chars;
}

/**
 * 数字・変数の文字・略語。空白を挟んで日本語に続くものを違反にする。
 *
 * - 数字は小数点と桁区切りを含めて1字句として読む。数字はASCIIの `0-9` だけ（決まりが言うのは半角の数字）。
 * - 大文字だけの語（`MCTS`・`PP`・`CPU`）は略語として読む。
 * - 1文字の英字は変数として読む。
 */
const TOKEN = /[0-9]+(?:[.,][0-9]+)*|[A-Z][A-Z0-9]*(?:-[0-9]+)?|[a-z]/uy;

/** コメントの太字。内側には改行以外のどの字も入る（JSの `.` は行区切り `U+2028`・`U+2029` に一致しないので、`[^\n]` と書く）。 */
const BOLD = /\*\*([^\n]+?)\*\*/gu;

/** `1つの`・`1人の`・`一つの` という数え方。 */
const COUNT_NOTES = /[\u0031\uFF11]つの|[\u0031\uFF11]人の|一つの/gu;

/** 文字（コードポイント）の位置から、UTF-16の添字への対応。 */
function codePointOffsets(text: string): number[] {
  const offsets: number[] = [];
  let unit = 0;
  for (const c of text) {
    offsets.push(unit);
    unit += c.length;
  }
  offsets.push(unit);
  return offsets;
}

function codePointLength(text: string): number {
  return Array.from(text).length;
}

/** `start` から始まる字句と、その次の位置（文字の位置）。 */
function tokenAt(
  text: string,
  offsets: readonly number[],
  start: number,
): { readonly token: string; readonly end: number } | undefined {
  TOKEN.lastIndex = offsets[start] ?? 0;
  const found = TOKEN.exec(text);
  if (found === null) {
    return undefined;
  }
  return { token: found[0], end: start + codePointLength(found[0]) };
}

/** `c` が字句の直前に来たとき、字句の続きとみなすか。 */
function tokenNeighborBefore(c: string): boolean {
  return (
    (c >= "0" && c <= "9") ||
    (c >= "A" && c <= "Z") ||
    (c >= "a" && c <= "z") ||
    c === "_" ||
    c === "." ||
    c === "|"
  );
}

/** `c` が字句の直後に来たとき、字句の続きとみなすか。 */
function tokenNeighborAfter(c: string): boolean {
  return (
    (c >= "0" && c <= "9") ||
    (c >= "A" && c <= "Z") ||
    (c >= "a" && c <= "z") ||
    c === "_" ||
    c === "|"
  );
}

/** 数字・変数・略語と日本語の間の空白。 */
function spaceHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const maskedText = masked.join("");
  const offsets = codePointOffsets(maskedText);
  const found: Hit[] = [];

  // 字句・空白・日本語の順。字句の先頭ごとに照らす。前から順に消費する照合では、長い字句（`MPL-2`）の後ろに隠れた短い字句（`2.0`）を読み落とす。
  let start = 0;
  while (start < masked.length) {
    const at = tokenAt(maskedText, offsets, start);
    if (at === undefined) {
      start += 1;
      continue;
    }
    if (start > 0 && tokenNeighborBefore(masked[start - 1] ?? "")) {
      start += 1;
      continue;
    }
    if (at.end < masked.length && tokenNeighborAfter(masked[at.end] ?? "")) {
      start += 1;
      continue;
    }
    let after = at.end;
    while (after < masked.length && (masked[after] === " " || masked[after] === "\u3000")) {
      after += 1;
    }
    // 照合が成立すれば、英語の句なので違反にしないときも、その先へ進む（隠れた字句を読まない）。
    if (after > at.end && after < masked.length && isJapaneseChar(masked[after] ?? "")) {
      if (!englishPhrase(at.token, masked.slice(0, start), masked.slice(after + 1))) {
        found.push({ position: start, kind: "space", hit: snippet(text, start, after + 1) });
      }
      start = after + 1;
      continue;
    }
    start += 1;
  }

  // 日本語・空白・字句の順。
  let japanese = 0;
  while (japanese < masked.length) {
    if (!isJapaneseChar(masked[japanese] ?? "")) {
      japanese += 1;
      continue;
    }
    let tokenStart = japanese + 1;
    while (
      tokenStart < masked.length &&
      (masked[tokenStart] === " " || masked[tokenStart] === "\u3000")
    ) {
      tokenStart += 1;
    }
    if (tokenStart === japanese + 1) {
      japanese += 1;
      continue;
    }
    const at = tokenAt(maskedText, offsets, tokenStart);
    if (at === undefined) {
      japanese += 1;
      continue;
    }
    if (at.end < masked.length && tokenNeighborAfter(masked[at.end] ?? "")) {
      japanese += 1;
      continue;
    }
    // 照合が成立すれば、英語の句なので違反にしないときも、その先へ進む。
    if (!englishPhrase(at.token, masked.slice(0, japanese), masked.slice(at.end))) {
      found.push({ position: japanese, kind: "space", hit: snippet(text, japanese, at.end) });
    }
    japanese = at.end;
  }
  return found;
}

/** 大文字の語が英語の句の一部か（`RUSH WARD` の `RUSH`）。略語なら偽。 */
function englishPhrase(
  token: string,
  before: readonly string[],
  after: readonly string[],
): boolean {
  const chars = charsOf(token);
  if (
    chars.length < 2 ||
    !isAscii(token) ||
    chars.some(isAsciiLowerCase) ||
    !chars.some(isAsciiUpperCase)
  ) {
    return false;
  }
  const latinBefore = (() => {
    let i = before.length;
    while (i > 0 && (before[i - 1] === " " || before[i - 1] === "\u3000")) {
      i -= 1;
    }
    const spaced = i < before.length;
    const end = i;
    while (i > 0 && isLatinWordChar(before[i - 1] ?? "")) {
      i -= 1;
    }
    return spaced && i < end && before.slice(i, end).some(isAsciiAlphabetic);
  })();
  const latinAfter = (() => {
    let i = 0;
    while (i < after.length && (after[i] === " " || after[i] === "\u3000")) {
      i += 1;
    }
    return i > 0 && i < after.length && isAsciiAlphabetic(after[i] ?? "");
  })();
  return latinBefore || latinAfter;
}

function isAscii(text: string): boolean {
  for (const c of text) {
    if ((c.codePointAt(0) ?? 0) > 0x7f) {
      return false;
    }
  }
  return true;
}

function isAsciiLowerCase(c: string): boolean {
  return c >= "a" && c <= "z";
}

function isAsciiUpperCase(c: string): boolean {
  return c >= "A" && c <= "Z";
}

function isAsciiAlphabetic(c: string): boolean {
  return isAsciiLowerCase(c) || isAsciiUpperCase(c);
}

function isLatinWordChar(c: string): boolean {
  return isAsciiAlphabetic(c) || isAsciiDigit(c) || c === "_" || c === "-";
}

function boldHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const maskedText = masked.join("");
  const found: Hit[] = [];
  for (const match of maskedText.matchAll(BOLD)) {
    const start = codePointLength(maskedText.slice(0, match.index));
    const end = start + codePointLength(match[0]);
    // 識別子の一部（`xoshiro256**`・`**kwargs`）は太字と読まない。
    if (start > 0 && isBoldNeighbor(masked[start - 1] ?? "")) {
      continue;
    }
    if (end < masked.length && isBoldNeighbor(masked[end] ?? "")) {
      continue;
    }
    const inner = maskedText.slice(match.index + 2, match.index + match[0].length - 2);
    const innerChars = charsOf(inner);
    const first = innerChars[0];
    const last = innerChars[innerChars.length - 1];
    if (first === undefined || isWhiteSpace(first) || last === undefined || isWhiteSpace(last)) {
      continue;
    }
    // 日本語の有無は問わない（決まりが禁じるのはコメントの太字そのもの）。
    found.push({ position: start, kind: "bold", hit: snippet(text, start, end) });
  }
  return found;
}

function isBoldNeighbor(c: string): boolean {
  return (
    (c >= "0" && c <= "9") ||
    (c >= "A" && c <= "Z") ||
    (c >= "a" && c <= "z") ||
    c === "_" ||
    c === "*"
  );
}

function dashHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const n = masked.length;
  const found: Hit[] = [];
  let i = 0;
  while (i < n) {
    if (!isDash(masked[i] ?? "") || (i > 0 && isDash(masked[i - 1] ?? ""))) {
      i += 1;
      continue;
    }
    let left = i;
    while (left > 0 && isSpaceOrTab(masked[left - 1] ?? "")) {
      left -= 1;
    }
    let leftStart = left;
    while (
      leftStart > 0 &&
      !isSpaceOrTab(masked[leftStart - 1] ?? "") &&
      !isDash(masked[leftStart - 1] ?? "")
    ) {
      leftStart -= 1;
    }
    let right = i;
    while (right < n && isDash(masked[right] ?? "")) {
      right += 1;
    }
    while (right < n && isSpaceOrTab(masked[right] ?? "")) {
      right += 1;
    }
    let rightEnd = right;
    while (rightEnd < n && !isSpaceOrTab(masked[rightEnd] ?? "")) {
      rightEnd += 1;
    }
    const before = masked.slice(leftStart, left);
    const after = masked.slice(right, rightEnd);
    if (isAsciiDigit(before[before.length - 1] ?? "") && isAsciiDigit(after[0] ?? "")) {
      // 数字と数字の間（`10—20枚` の範囲）は文をつながない。
      i += 1;
      continue;
    }
    const afterStartsUrl =
      (after.length >= 7 && after.slice(0, 7).join("") === "http://") ||
      (after.length >= 8 && after.slice(0, 8).join("") === "https://");
    if (
      before.some(isJapaneseChar) &&
      (after.some(isJapaneseChar) || after.length === 0) &&
      !afterStartsUrl
    ) {
      found.push({ position: i, kind: "dash", hit: snippet(text, leftStart, rightEnd) });
      i = Math.max(rightEnd, i + 1);
      continue;
    }
    i += 1;
  }
  return found;
}

function isAsciiDigit(c: string): boolean {
  return c >= "0" && c <= "9";
}

function parenHits(text: readonly string[], masked: readonly string[]): Hit[] {
  const opens: number[] = [];
  for (let index = 0; index < masked.length; index += 1) {
    const c = masked[index] ?? "";
    if (c === "（" || c === "(") {
      opens.push(index);
    } else if ((c === "）" || c === ")") && opens.length > 0) {
      opens.pop();
    }
  }
  const first = opens[0];
  if (first === undefined) {
    return [];
  }
  return [{ position: first, kind: "paren", hit: snippet(text, first, text.length) }];
}

function bannedHits(masked: readonly string[]): Hit[] {
  const found: Hit[] = [];
  for (const word of BANNED_WORDS) {
    const needle = charsOf(word);
    let from = 0;
    let position = findFrom(masked, from, needle);
    while (position !== undefined) {
      found.push({ position, kind: "banned-word", hit: word });
      from = position + needle.length;
      position = findFrom(masked, from, needle);
    }
  }
  return found;
}

function compareHits(a: Hit, b: Hit): number {
  if (a.position !== b.position) {
    return a.position - b.position;
  }
  return a.kind < b.kind ? -1 : a.kind > b.kind ? 1 : 0;
}

function isDash(c: string): boolean {
  return c === "\u2014" || c === "\u2015";
}

function isJapaneseChar(c: string): boolean {
  const code = c.codePointAt(0) ?? 0;
  return (
    c === "々" ||
    c === "〆" ||
    c === "〇" ||
    (code >= 0x3041 && code <= 0x30fa) ||
    (code >= 0x30fc && code <= 0x30ff) ||
    (code >= 0x3400 && code <= 0x4dbf) ||
    (code >= 0x4e00 && code <= 0x9fff) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xff66 && code <= 0xff9f)
  );
}

/** 漢字。CJK統合漢字（拡張A・互換）と繰り返しの「々」。かなと記号は含めない。 */
function isKanji(c: string): boolean {
  const code = c.codePointAt(0) ?? 0;
  return (
    c === "々" ||
    (code >= 0x3400 && code <= 0x4dbf) ||
    (code >= 0x4e00 && code <= 0x9fff) ||
    (code >= 0xf900 && code <= 0xfaff)
  );
}

// --- 幅の直し ---------------------------------------------------------------

/** 幅の直しの結果。 */
export interface WidthFix {
  /** 直したファイルの行。 */
  readonly lines: string[];
  /** 直せなかった行。 */
  readonly unfixable: readonly UnfixableLine[];
}

/** 幅の決まりに反したまま残る行。 */
export interface UnfixableLine {
  /** ファイルの中の行番号（1から）。 */
  readonly line: number;
  readonly kind: string;
  readonly width: number;
  readonly sentences: number;
}

/** コメントの行を、字下げ・印・本文に分けたもの。 */
interface CommentPrefix {
  /** 行頭の空白。 */
  readonly indent: string;
  /** 1行目で本文の前にある字（字下げ・コード・印）。 */
  readonly head: string;
  /** 続きの行で本文の前にある字（字下げ・印）。 */
  readonly continuation: string;
  /** 印と本文の間の空白。 */
  readonly separator: string;
  /** 印と空白を除いたコメントの本文。 */
  readonly content: string;
  /** この行でコメントを閉じる印。閉じなければ空。 */
  readonly close: string;
}

/** 箇条書きの続きに要る字下げ。`- ` は2、`1. ` は3。 */
function listIndent(content: string): string {
  const marker = content.match(/^(?:[-*+] |[0-9]+\. )/u);
  return marker === null ? "" : " ".repeat(marker[0].length);
}

/** 字の並びの先頭の空白（マークダウンの字下げも含む）。 */
function leadingWhitespace(text: string): string {
  let end = 0;
  while (end < text.length && isSpaceOrTab(text[end] ?? "")) {
    end += 1;
  }
  return text.slice(0, end);
}

/**
 * 行のコメントの印を読む。`body` は `proseByLine` が返した本文。
 *
 * Python の本文は `#` を含むので、`#` で始まるときは `#` を印として分ける。
 * `//` などの印を読めない行でも、ブロックコメントの `*` の行ならその印で分ける。
 */
function commentPrefix(text: string, body: string, python: boolean): CommentPrefix | undefined {
  if (body === "") {
    return undefined;
  }
  // 同じ行で閉じるブロックコメントは、閉じる印を最後の行に残す。
  let target = text;
  let close = "";
  if (!target.endsWith(body) && target.endsWith(`${body}*/`)) {
    target = target.slice(0, target.length - 2);
    close = "*/";
  }
  if (!target.endsWith(body)) {
    return undefined;
  }
  const before = target.slice(0, target.length - body.length);
  const indent = leadingWhitespace(target);
  if (python && body.startsWith("#")) {
    const separator = leadingWhitespace(body.slice(1));
    return {
      indent,
      head: `${before}#`,
      continuation: `${indent}#`,
      separator,
      content: body.slice(1 + separator.length),
      close,
    };
  }
  const marker = commentMarker(before);
  if (marker !== undefined) {
    const separator = leadingWhitespace(body);
    return {
      indent,
      head: before,
      continuation: indent + marker,
      separator,
      content: body.slice(separator.length),
      close,
    };
  }
  return blockCommentPrefix(target, before, indent, close);
}

/**
 * ブロックコメントの行の印を読む。読めなければ `undefined`。
 *
 * `/** 説明` の1行目は `/**` で始め、続きは ` * ` で始める。` * 説明` の行はそのまま ` * ` で始める。
 * `close` は呼び出し側が行末から外した閉じる印で、最後の行に付ける。閉じる印だけの行は読まない。
 */
function blockCommentPrefix(
  text: string,
  before: string,
  indent: string,
  close: string,
): CommentPrefix | undefined {
  const rest = text.slice(indent.length);
  if (before === "" && rest.startsWith("*") && !rest.startsWith("*/")) {
    const separator = leadingWhitespace(rest.slice(1));
    return {
      indent,
      head: `${indent}*`,
      continuation: `${indent}*`,
      separator,
      content: rest.slice(1 + separator.length),
      close,
    };
  }
  if (before.endsWith("/*") && rest.startsWith("/*")) {
    const marker = rest.startsWith("/**") ? "/**" : "/*";
    const separator = leadingWhitespace(rest.slice(marker.length));
    return {
      indent,
      head: indent + marker,
      continuation: `${indent} *`,
      separator,
      content: rest.slice(marker.length + separator.length),
      close,
    };
  }
  return undefined;
}

/**
 * 行頭からコメントの本文の直前までの字の末尾にあるコメントの印。
 *
 * `//`・`///`・`//!`・`#` だけを印とし、`/*` などの印は読まない（ブロックコメントは別に読む）。
 */
function commentMarker(before: string): string | undefined {
  if (before.endsWith("#")) {
    return "#";
  }
  let end = before.length;
  if (end > 0 && before[end - 1] === "!") {
    end -= 1;
  }
  let start = end;
  while (start > 0 && before[start - 1] === "/") {
    start -= 1;
  }
  return end - start >= 2 ? before.slice(start) : undefined;
}

/** 文の区切りで本文を分ける。区切りの「。」は前の部分に入れる。 */
function chunksAt(content: string, breaks: readonly number[]): string[] {
  const chars = charsOf(content);
  const chunks: string[] = [];
  let start = 0;
  for (const position of breaks) {
    chunks.push(chars.slice(start, position + 1).join(""));
    start = position + 1;
  }
  chunks.push(chars.slice(start).join(""));
  return chunks;
}

/**
 * 長いコメントの行を、文の切れ目で改行した行にする。
 *
 * 改行は「。」の後ろだけに入れ、字は変えない。次の行は同じ字下げと同じコメントの印で始める。
 * `/*`・`/**` で始まる行の続きは ` * ` で始める。その行に文の区切りが無いとき（1文だけの行）と、印を読めないときは `undefined`。
 */
function splitCommentLine(text: string, body: string, python: boolean): string[] | undefined {
  const prefix = commentPrefix(text, body, python);
  if (prefix === undefined) {
    return undefined;
  }
  const chunks = chunksAt(prefix.content, sentenceBreakPositions(prefix.content));
  if (chunks.length < 2) {
    return undefined;
  }
  const head = prefix.head + prefix.separator;
  // 箇条書きの続きは、どの印のコメントでも項目の中として読めるよう字下げする。
  const indent = listIndent(prefix.content);
  const continuation = prefix.continuation + indent + prefix.separator;
  const lines: string[] = [];
  let current = head + (chunks[0] ?? "");
  let width = displayWidth(current);
  for (let index = 1; index < chunks.length; index += 1) {
    const chunk = chunks[index] ?? "";
    // 150桁に収まる文は同じ行に残す。収まらなければ次の行を始める。
    if (width + displayWidth(chunk) <= 150) {
      current += chunk;
      width += displayWidth(chunk);
      continue;
    }
    lines.push(current);
    current = continuation + chunk;
    width = displayWidth(current);
  }
  lines.push(current + prefix.close);
  return lines;
}

/** `.py` のファイルか。Python の本文は `#` を含むので、印の読み方を変える。 */
function isPython(path: string): boolean {
  return inList(suffix(path), PYTHON);
}

/** コメント本文の対応 `prose` を使って、幅の決まりに反したコメントの行を改行する。 */
export function splitWidthLines(path: string, lines: readonly string[], prose: Prose): string[] {
  if (isMarkdown(path)) {
    return [...lines];
  }
  const python = isPython(path);
  const fixed: string[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const text = lines[index] ?? "";
    const body = prose.get(index + 1);
    if (body === undefined || copyBody(body) !== undefined) {
      fixed.push(text);
      continue;
    }
    if (widthFinding(text, body) === undefined) {
      fixed.push(text);
      continue;
    }
    const split = splitCommentLine(text, body, python);
    if (split === undefined) {
      fixed.push(text);
      continue;
    }
    fixed.push(...split);
  }
  return fixed;
}

/** 直した後の行のうち、幅の決まりに反したまま残る行。 */
export function unfixableWidthLines(lines: readonly string[], prose: Prose): UnfixableLine[] {
  const found: UnfixableLine[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const text = lines[index] ?? "";
    const body = prose.get(index + 1);
    if (body === undefined || copyBody(body) !== undefined) {
      continue;
    }
    const finding = widthFinding(text, body);
    if (finding === undefined) {
      continue;
    }
    found.push({
      line: index + 1,
      kind: finding.kind,
      width: finding.width,
      sentences: finding.sentences,
    });
  }
  return found;
}

/** 幅の決まりに反したコメントの行を直し、直せなかった行を返す。 */
export function fixWidthLines(path: string, lines: readonly string[]): WidthFix {
  const fixed = splitWidthLines(path, lines, proseByLine(path, lines));
  return { lines: fixed, unfixable: unfixableWidthLines(fixed, proseByLine(path, fixed)) };
}

// --- 報告 -------------------------------------------------------------------

/** 見つけた違反と注意。 */
export class Findings {
  readonly violations: Finding[] = [];
  readonly warnings: Finding[] = [];

  /** 差分のファイルの変わった行を判定する。`lines` はファイルの行、`prose` は行番号から本文への対応。 */
  checkFile(file: ChangedFile, lines: readonly string[], prose: Prose): void {
    const document = isMarkdown(file.path);
    for (const number of file.lines) {
      if (number < 1 || number > lines.length) {
        continue;
      }
      const text = prose.get(number);
      if (text === undefined) {
        continue;
      }
      const body = copyBody(text);
      // 幅は日本語の有無によらず、コメントの行すべてで見る。
      if (body === undefined && !document) {
        for (const hit of widthHits(lines[number - 1] ?? "", text)) {
          this.violations.push({
            path: file.path,
            line: number,
            kind: hit.kind,
            hit: hit.hit,
          });
        }
      }
      if (!hasJapanese(text)) {
        continue;
      }
      if (body !== undefined) {
        // 写した区画は文体を判定しない。印の無い `｜` の行だけを違反にする。
        if (body.startsWith("｜") && !continuationIsMarked(prose, number)) {
          const chars = charsOf(text);
          this.violations.push({
            path: file.path,
            line: number,
            kind: "copy",
            hit: snippet(chars, 0, chars.length),
          });
        }
        continue;
      }
      const chars = charsOf(text);
      const heading =
        document && chars.find((c) => c !== " " && c !== "\t" && c !== "\n" && c !== "\r") === "#";
      for (const hit of checkLine(chars, !document, heading)) {
        this.violations.push({
          path: file.path,
          line: number,
          kind: hit.kind,
          hit: hit.hit,
        });
      }
      for (const hit of noteLine(chars)) {
        this.warnings.push({
          path: file.path,
          line: number,
          kind: hit.kind,
          hit: hit.hit,
        });
      }
    }
  }

  /** 報告を書き、終了コードを返す。違反があれば1。注意は終了コードに効かない。 */
  write(): { readonly code: number; readonly text: string } {
    let text = "";
    for (const finding of this.violations) {
      text += `${"VIOLATION".padEnd(14)}${finding.kind.padEnd(14)}${finding.path}:${finding.line}  ${finding.hit}\n`;
    }
    for (const finding of this.warnings) {
      text += `${"WARNING".padEnd(14)}${finding.kind.padEnd(14)}${finding.path}:${finding.line}  ${finding.hit}\n`;
    }
    text += `${this.violations.length} violation(s), ${this.warnings.length} warning(s)\n`;
    return { code: this.violations.length === 0 ? 0 : 1, text };
  }
}

// --- git --------------------------------------------------------------------

interface GitResult {
  readonly code: number;
  readonly stdout: Buffer;
}

/** `git -C root <args>` を走らせ、終了コードと標準出力を返す。走らせられなければ `undefined`。 */
async function gitTry(root: string, args: readonly string[]): Promise<GitResult | undefined> {
  try {
    const result = await runProcess(
      "git",
      ["-C", root, "-c", "core.quotePath=false", ...args],
      root,
    );
    return { code: result.code, stdout: result.stdout };
  } catch {
    return undefined;
  }
}

/** `git -C root <args>` の標準出力。失敗はエラーにする。 */
async function gitText(root: string, args: readonly string[]): Promise<string> {
  let result;
  try {
    result = await runProcess("git", ["-C", root, "-c", "core.quotePath=false", ...args], root);
  } catch (error) {
    throw new Error(`cannot run git: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`git ${args.join(" ")} failed: ${result.stderr.toString("utf8").trim()}`);
  }
  return result.stdout.toString("utf8");
}

// --- コマンド ---------------------------------------------------------------

/** 範囲に入るファイルと、その中身（`head` の側。`head` が無ければ作業ツリー）。 */
interface Source {
  readonly file: ChangedFile;
  readonly content: string;
}

/** 範囲に入るファイルを集め、中身を読む。 */
async function collectSources(
  root: string,
  base: string,
  head: string | undefined,
): Promise<Source[]> {
  const point = await diffBase(root, base, head);
  const args = ["diff", "--unified=0", "--find-renames", "--no-color", point];
  if (head !== undefined) {
    args.push(head);
  }
  const changed = parseChangedLines(await gitText(root, args)).filter((file) => inScope(file.path));
  const sources: Source[] = [];
  if (head !== undefined) {
    const contents = await readAtHead(
      root,
      head,
      changed.map((file) => file.path),
    );
    for (const file of changed) {
      const content = contents.get(file.path);
      if (content !== undefined) {
        sources.push({ file, content });
      }
    }
  } else {
    for (const file of changed) {
      const content = await readWorktree(root, file.path);
      if (content !== undefined) {
        sources.push({ file, content });
      }
    }
  }
  // 追跡していない新しいファイルは差分に出ないので、全部の行が足された行として見る。
  const untracked =
    head === undefined
      ? (await gitText(root, ["ls-files", "--others", "--exclude-standard", "-z"]))
          .split("\0")
          .filter((path) => path !== "")
      : [];
  for (const path of newFiles(changed, untracked, head)) {
    const content = await readWorktree(root, path);
    if (content === undefined) {
      continue;
    }
    sources.push({ file: { path, lines: lineNumbers(content) }, content });
  }
  return sources;
}

/** 追跡するファイルの全部を、すべての行を足された行として読む。 */
async function collectAllSources(root: string): Promise<Source[]> {
  const tracked = (await gitText(root, ["ls-files", "-z"]))
    .split("\0")
    .filter((path) => path !== "" && inScope(path));
  const sources: Source[] = [];
  for (const path of tracked) {
    const content = await readWorktree(root, path);
    if (content === undefined) {
      continue;
    }
    sources.push({ file: { path, lines: lineNumbers(content) }, content });
  }
  return sources;
}

/** 集めたファイルを判定し、報告を書く。 */
async function checkSources(root: string, sources: readonly Source[]): Promise<number> {
  const pythons = await pythonProse(
    root,
    sources
      .filter((source) => inList(suffix(source.file.path), PYTHON))
      .map((source) => ({ path: source.file.path, source: source.content })),
  );
  const findings = new Findings();
  for (const source of sources) {
    const lines = source.content.split("\n");
    const prose = inList(suffix(source.file.path), PYTHON)
      ? (pythons.get(source.file.path) ?? new Map<number, string>())
      : proseByLine(source.file.path, lines);
    findings.checkFile(source.file, lines, prose);
  }
  const report = findings.write();
  process.stdout.write(report.text);
  return report.code;
}

/** 追跡していないファイルのうち、差分に無くて検査の対象になるもの。`head` を渡したときは空。 */
export function newFiles(
  files: readonly ChangedFile[],
  untracked: readonly string[],
  head: string | undefined,
): string[] {
  if (head !== undefined) {
    return [];
  }
  const seen = new Set(files.map((file) => file.path));
  return untracked.filter((path) => path !== "" && inScope(path) && !seen.has(path));
}

/** 使い方の文。 */
const USAGE = [
  "usage:",
  "  pnpm ward ja-style <base> [<head>]",
  "  pnpm ward ja-style --all",
  "  pnpm ward ja-style --fix-width [<file>...]",
  "  pnpm ward ja-style --help",
  "",
  "Checks the style of the Japanese in the lines that <base>..<head> added or changed, and",
  "the width of every comment line (with or without Japanese; .md files are not measured).",
  "Without <head>, the working tree and the index are checked; without <base> the command exits 2.",
  "--all checks every line of every tracked file that the check reads, not only the changes.",
  "",
  "--fix-width splits comment lines that are wider than 150 columns and hold two or more",
  "sentences at the sentence ends. Without files, it fixes every tracked file that the check",
  "reads. Lines it cannot split are printed as UNFIXED and left for a person: a sentence alone",
  "wider than 200 columns, or a comment whose marker the command cannot rewrite. The command",
  "exits 1 while such lines remain.",
].join("\n");

/** 引数のパスを、リポジトリの中の `/` 区切りのパスにする。リポジトリの外なら `undefined`。 */
function repositoryPath(root: string, path: string): string | undefined {
  const rest = relative(root, resolve(root, path));
  if (rest === "" || isAbsolute(rest) || rest === ".." || rest.startsWith(`..${sep}`)) {
    return undefined;
  }
  return rest.split(sep).join("/");
}

/** 追跡していて、ja-style が本文を読むファイル。`.md` は幅を見ないので除く。 */
async function trackedFiles(root: string): Promise<string[]> {
  const text = await gitText(root, ["ls-files", "-z"]);
  return text.split("\0").filter((path) => path !== "" && inScope(path) && !isMarkdown(path));
}

/** `--fix-width` を回し、直した行と直せなかった行を報告する。 */
async function runFixWidth(root: string, paths: readonly string[]): Promise<number> {
  const explicit = paths.length > 0;
  let files: string[];
  if (!explicit) {
    try {
      files = await trackedFiles(root);
    } catch (error) {
      console.error(describeError(error));
      return 1;
    }
  } else {
    files = [];
    for (const path of paths) {
      const relativePath = repositoryPath(root, path);
      if (relativePath === undefined) {
        console.error(`not in the repository: ${path}`);
        return 2;
      }
      if (!inScope(relativePath)) {
        console.error(`not a file the check reads: ${path}`);
        return 2;
      }
      if (!isMarkdown(relativePath)) {
        files.push(relativePath);
      }
    }
  }
  let changed = 0;
  let added = 0;
  const unfixable: (UnfixableLine & { readonly path: string })[] = [];
  for (const path of files) {
    const content = await readWorktree(root, path);
    if (content === undefined) {
      if (explicit) {
        console.error(`cannot read: ${path}`);
        return 2;
      }
      continue;
    }
    const lines = content.split("\n");
    // Python の本文は `#` と docstring の構文木を読んで得るので、このコマンドでは Python に任せる。
    const python = isPython(path);
    const input = python
      ? ((await pythonProse(root, [{ path, source: content }])).get(path) ??
        new Map<number, string>())
      : proseByLine(path, lines);
    const fixedLines = splitWidthLines(path, lines, input);
    const text = fixedLines.join("\n");
    const output =
      text === content
        ? input
        : python
          ? ((await pythonProse(root, [{ path, source: text }])).get(path) ??
            new Map<number, string>())
          : proseByLine(path, fixedLines);
    if (text !== content) {
      await writeFile(join(root, path), text, "utf8");
      changed += 1;
      added += fixedLines.length - lines.length;
    }
    for (const line of unfixableWidthLines(fixedLines, output)) {
      unfixable.push({ path, ...line });
    }
  }
  let report = "";
  for (const line of unfixable) {
    report += `${"UNFIXED".padEnd(14)}${line.kind.padEnd(14)}${line.path}:${line.line}  ${line.width}桁 ${line.sentences}文\n`;
  }
  report += `${added} line(s) split, ${changed} file(s) changed, ${unfixable.length} line(s) left\n`;
  process.stdout.write(report);
  return unfixable.length === 0 ? 0 : 1;
}

/** 引数を読み、検査を回して終了コードを返す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  let parsed;
  try {
    parsed = parseArgs({
      args: [...args],
      options: {
        all: { type: "boolean" },
        "fix-width": { type: "boolean" },
        help: { type: "boolean", short: "h" },
      },
      allowPositionals: true,
      strict: true,
    });
  } catch (error) {
    console.error(describeError(error));
    return 2;
  }
  if (parsed.values.help === true) {
    console.log(USAGE);
    return 0;
  }
  if (parsed.values.all === true && parsed.values["fix-width"] === true) {
    console.error("--all and --fix-width cannot be used together");
    return 2;
  }
  if (parsed.values["fix-width"] === true) {
    return runFixWidth(root, parsed.positionals);
  }
  if (parsed.values.all === true) {
    if (parsed.positionals.length > 0) {
      console.error(`unexpected argument: ${parsed.positionals[0] ?? ""}`);
      return 2;
    }
    try {
      return await checkSources(root, await collectAllSources(root));
    } catch (error) {
      console.error(describeError(error));
      return 1;
    }
  }
  const [base, head, extra] = parsed.positionals;
  if (base === undefined) {
    console.error("a base revision is required");
    return 2;
  }
  if (extra !== undefined) {
    console.error(`unexpected argument: ${extra}`);
    return 2;
  }
  try {
    return await checkSources(root, await collectSources(root, base, head));
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}
