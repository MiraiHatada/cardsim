// `.cargo/config.toml` の `[env]`：cargo が子のプロセスに渡す環境変数。
//
// `ward` の入口が起動のときにこの表を1回読み、`process.env` に足す。
// 値は `ward` のコマンドが起こす子（テストの実行ファイル・`uv`・`git` など）にも引き継がれる。
// 読むのは `[env]` の表の `NAME = "値"` と `NAME = { value = "値", relative = true|false, force = true|false }` だけで、表の中のほかの形は誤りにする（黙って飛ばさない）。
// `relative = true` の値は `.cargo/` の親（ルート）からの相対パスとして絶対パスにする。
// `force` が無いか false なら、環境に既にある値が勝つ。`[env]` の外では `[env]` の見出しだけを探し、ほかの行は読まない。
// `[env]` の中の `[` で始まる行は次の表の見出しとみなして表を閉じる。
// cargo が `[env]` と読む別の書き方（`["env"]`・`env.NAME = …`・`[env.NAME]`）は読まずに飛ばす（このリポジトリは使わない。見分けるにはTOMLのパーサーが要る）。
import { readFile } from "node:fs/promises";
import { join, resolve } from "node:path";

import { describeError } from "./json.ts";

/** `[env]` の1行。 */
export interface CargoEnvEntry {
  readonly name: string;
  /** 値。`loadCargoEnv` は `relative` の値を絶対パスに直して返す。 */
  readonly value: string;
  /** 値を `.cargo/` の親（リポジトリのルート）からの相対パスとして扱う。 */
  readonly relative: boolean;
  /** 環境に既にある値より勝つ。 */
  readonly force: boolean;
  /** 行の番号（1から）。 */
  readonly line: number;
}

/** ファイルの名前（誤りの文に使う）。 */
const CONFIG_PATH = ".cargo/config.toml";

/** `.cargo/config.toml` の `[env]` を読む。ファイルか表が無ければ空。相対の値はルートからの絶対パスにする。 */
export async function loadCargoEnv(root: string): Promise<readonly CargoEnvEntry[]> {
  const path = join(root, ".cargo", "config.toml");
  let text: string;
  try {
    text = await readFile(path, "utf8");
  } catch (error) {
    if (isMissingFile(error)) {
      return [];
    }
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
  return parseCargoEnv(text, CONFIG_PATH).map((entry) =>
    entry.relative ? { ...entry, value: resolve(root, entry.value) } : entry,
  );
}

/** `[env]` の見出しの行（後ろに注があってよい）。 */
const ENV_HEADER = /^\[\s*env\s*\]\s*(?:#.*)?$/u;

/**
 * `[env]` の表を読む。`[env]` の外の行は、ほかの表の中身も複数行の配列も読まずに飛ばす。
 * `where` は誤りの文に出すファイルの名前。
 */
export function parseCargoEnv(text: string, where: string = CONFIG_PATH): readonly CargoEnvEntry[] {
  const entries: CargoEnvEntry[] = [];
  let inEnv = false;
  let sawEnv = false;
  const lines = text.split("\n");
  for (let index = 0; index < lines.length; index += 1) {
    const line = (lines[index] ?? "").replace(/\r$/u, "").trim();
    const number = index + 1;
    if (line === "" || line.startsWith("#")) {
      continue;
    }
    if (ENV_HEADER.test(line)) {
      if (sawEnv) {
        throw new Error(`${where}:${number.toString()}: the [env] table is written twice`);
      }
      sawEnv = true;
      inEnv = true;
      continue;
    }
    if (!inEnv) {
      continue;
    }
    // `[env]` の値は1行で書くので、値の行は `[` で始まらない。`[` で始まる行は次の表の見出しとみなす。
    if (line.startsWith("[")) {
      inEnv = false;
      continue;
    }
    entries.push(parseEntry(line, where, number));
  }
  return entries;
}

/** `[env]` の1行を読む。 */
function parseEntry(line: string, where: string, number: number): CargoEnvEntry {
  const equals = line.indexOf("=");
  if (equals < 0) {
    throw new Error(`${where}:${number.toString()}: unknown form of an [env] line: ${line}`);
  }
  const name = line.slice(0, equals).trim();
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/u.test(name)) {
    throw new Error(`${where}:${number.toString()}: unknown variable name: ${name}`);
  }
  const rest = line.slice(equals + 1).trimStart();
  if (rest.startsWith('"')) {
    const text = parseString(rest, where, number);
    checkTrailing(text.rest, where, number);
    return { name, value: text.value, relative: false, force: false, line: number };
  }
  if (rest.startsWith("{")) {
    const table = parseTable(rest, where, number);
    return { name, value: table.value, relative: table.relative, force: table.force, line: number };
  }
  throw new Error(`${where}:${number.toString()}: unknown form of an [env] line: ${line}`);
}

/** 値の後ろに残ってよいのは空白と注だけ。 */
function checkTrailing(rest: string, where: string, number: number): void {
  const after = rest.trimStart();
  if (after !== "" && !after.startsWith("#")) {
    throw new Error(`${where}:${number.toString()}: unexpected text after the value: ${after}`);
  }
}

/** `"…"` の文字列を読む。返す `rest` は閉じた引用符の後ろ。 */
function parseString(
  text: string,
  where: string,
  number: number,
): { readonly value: string; readonly rest: string } {
  let value = "";
  for (let index = 1; index < text.length; index += 1) {
    const character = text[index] ?? "";
    if (character === '"') {
      return { value, rest: text.slice(index + 1) };
    }
    if (character !== "\\") {
      value += character;
      continue;
    }
    const escaped = text[index + 1] ?? "";
    const replacements: Readonly<Record<string, string>> = {
      "\\": "\\",
      '"': '"',
      n: "\n",
      t: "\t",
      r: "\r",
    };
    const replacement = replacements[escaped];
    if (replacement === undefined) {
      throw new Error(`${where}:${number.toString()}: unknown escape in a string: \\${escaped}`);
    }
    value += replacement;
    index += 1;
  }
  throw new Error(`${where}:${number.toString()}: an unterminated string`);
}

/** `{ … }` の表を読む。知らない鍵は誤り。 */
function parseTable(
  text: string,
  where: string,
  number: number,
): { readonly value: string; readonly relative: boolean; readonly force: boolean } {
  const close = text.lastIndexOf("}");
  if (close < 0) {
    throw new Error(`${where}:${number.toString()}: an unterminated table`);
  }
  checkTrailing(text.slice(close + 1), where, number);
  let value: string | undefined;
  let relative = false;
  let force = false;
  const seen = new Set<string>();
  for (const part of splitEntries(text.slice(1, close))) {
    const piece = part.trim();
    if (piece === "") {
      continue;
    }
    const equals = piece.indexOf("=");
    if (equals < 0) {
      throw new Error(`${where}:${number.toString()}: unknown form in an [env] table: ${piece}`);
    }
    const key = piece.slice(0, equals).trim();
    const raw = piece.slice(equals + 1).trim();
    if (seen.has(key)) {
      throw new Error(`${where}:${number.toString()}: ${key} is written twice in an [env] table`);
    }
    seen.add(key);
    if (key === "value") {
      const parsed = parseString(raw, where, number);
      if (parsed.rest.trim() !== "") {
        throw new Error(`${where}:${number.toString()}: unexpected text after the value`);
      }
      value = parsed.value;
      continue;
    }
    if (key === "relative" || key === "force") {
      const flag = parseBoolean(raw, where, number);
      if (key === "relative") {
        relative = flag;
      } else {
        force = flag;
      }
      continue;
    }
    throw new Error(`${where}:${number.toString()}: unknown key in an [env] table: ${key}`);
  }
  if (value === undefined) {
    throw new Error(`${where}:${number.toString()}: an [env] table has no value`);
  }
  return { value, relative, force };
}

/** 表の中身を、文字列の外の `,` で分ける。 */
function splitEntries(body: string): readonly string[] {
  const parts: string[] = [];
  let start = 0;
  let inString = false;
  for (let index = 0; index < body.length; index += 1) {
    const character = body[index] ?? "";
    if (inString) {
      if (character === "\\") {
        index += 1;
      } else if (character === '"') {
        inString = false;
      }
      continue;
    }
    if (character === '"') {
      inString = true;
      continue;
    }
    if (character === ",") {
      parts.push(body.slice(start, index));
      start = index + 1;
    }
  }
  parts.push(body.slice(start));
  return parts;
}

/** `true` か `false`。 */
function parseBoolean(text: string, where: string, number: number): boolean {
  if (text === "true") {
    return true;
  }
  if (text === "false") {
    return false;
  }
  throw new Error(`${where}:${number.toString()}: true or false is expected: ${text}`);
}

/**
 * `environment` に `[env]` を足す（書き換える）。`force` が無いか false の行は、環境に同じ名前（大文字・小文字を区別しない）があれば足さない。
 * `force = true` の行は同じ名前の値を上書きする。
 */
export function applyCargoEnv(
  environment: Record<string, string | undefined>,
  entries: readonly CargoEnvEntry[],
): void {
  for (const entry of entries) {
    const existing = existingName(environment, entry.name);
    if (existing !== undefined) {
      if (!entry.force) {
        continue;
      }
      delete environment[existing];
    }
    environment[entry.name] = entry.value;
  }
}

/** 環境の中の、名前が同じ（大文字・小文字を区別しない）変数。 */
function existingName(
  environment: Readonly<Record<string, string | undefined>>,
  name: string,
): string | undefined {
  const wanted = name.toLowerCase();
  return Object.keys(environment).find((key) => key.toLowerCase() === wanted);
}

/** ファイルが無いことによる誤りか。 */
function isMissingFile(error: unknown): boolean {
  return typeof error === "object" && error !== null && "code" in error && error.code === "ENOENT";
}
