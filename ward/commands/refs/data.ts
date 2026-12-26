// `pnpm ward refs` が読むカードのデータと、用語集・キーワード・FAQの文面。
//
// カードの名前と文面は取得したデータ（`data/fetched/cards.json`）から読む。
// 用語集・キーワード・FAQの文面は、`data/fetched` の `REFERENCE_FILES` から読む。
// 印の行に書くコストとスタッツはビルドのカードIDテーブル（`crates/cards/card_id_table.txt`・`card_printings.txt`）から読む。
// クレスト・結晶・アクセラレートは「<種類>：<親の名前>」の別のカードとして載る。再録の印刷IDは元のカードと同じ名前とスタッツを引く。
// 取得のデータの変換の検査は写さない。それは `crates/raw` の仕事で、ここは目録の名前を引くだけ。
import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { isMissingFile } from "../../lib/fs.ts";
import { trimEndWhitespace, trimWhitespace } from "../../lib/ja-style-read.ts";
import { describeError, isRecord, parseJson } from "../../lib/json.ts";

/** カードの文面を持つ欄の名前。どこにあっても、その中のすべての文字列を照らす。
 * 効果文・フレーバー・スタイルの進化後のフレーバー・カードQ&A。 */
export const TEXT_KEYS: readonly string[] = [
  "skill_text",
  "flavour_text",
  "evo_flavour_text",
  "questions",
];

/** 名前の部分として数えない語の一覧（リポジトリのルートから）。公開版にも残る。 */
export const EXCLUDED_NAME_PARTS_FILE = "ward/rules/excluded-name-parts.txt";

/** カードIDで引く名前と、照らす公式の文面。 */
export interface Cards {
  /** 名前（本体とスタイル）。クレストなどは「クレスト：親の名前」。 */
  readonly names: ReadonlyMap<number, readonly string[]>;
  /** 照らす公式の文面（画面に出す形）。空白を除く前。 */
  readonly texts: readonly string[];
  /** cards.json を読めたか。読めなければ名前の照合とカードの文面の写しの検査を飛ばす。 */
  readonly available: boolean;
  /** データにある名前すべて（本体とスタイル）。 */
  readonly allNames: readonly string[];
}

/** カードのデータを読む。無ければ `available` を false にして返す。 */
export async function loadCards(root: string): Promise<Cards> {
  return await loadCardsAt(join(root, "data", "fetched", "cards.json"));
}

/** `path` のカードのデータを読む。無ければ `available` を false にして返す。 */
export async function loadCardsAt(path: string): Promise<Cards> {
  let bytes: Uint8Array;
  try {
    bytes = await readFile(path);
  } catch (error) {
    if (isMissingFile(error)) {
      return unavailableCards();
    }
    throw new Error(`cannot read the card data ${path}: ${describeError(error)}`, {
      cause: error,
    });
  }
  const text = decodeUtf8(bytes);
  if (text === undefined) {
    throw new Error(`cannot read the card data ${path}: invalid UTF-8`);
  }
  let value: unknown;
  try {
    value = parseJson(text, path);
  } catch (error) {
    throw new Error(`cannot read the card data ${path}: ${describeError(error)}`, {
      cause: error,
    });
  }
  const rootValue = cardRoot(value, path);
  const details = cardDetails(rootValue, path);
  const names = cardNames(details, specificEffects(rootValue));
  const texts: string[] = [];
  collectUnderKeys(rootValue, TEXT_KEYS, texts);
  return { names, texts, available: true, allNames: namesInOrder(names) };
}

/** 読めなかったカードのデータ。 */
function unavailableCards(): Cards {
  return { names: new Map(), texts: [], available: false, allNames: [] };
}

// --- 用語集・キーワード・FAQ --------------------------------------------------

/** 用語集・キーワード・FAQのファイル（`data/fetched` からの名前）。書き出しもこの一覧を読む。 */
export const REFERENCE_FILES: readonly string[] = ["glossary.json", "keywords.json", "faq.json"];

/** 用語集・キーワード・FAQの文面。 */
export interface References {
  /** 照らす文面（画面に出す形）。空白を除く前。 */
  readonly texts: readonly string[];
  /** 3つのファイルが揃っていたか。1つでも無ければ用語集・キーワード・FAQの写しの検査を飛ばす。 */
  readonly available: boolean;
}

/** 用語集・キーワード・FAQを `data/fetched` から読む。 */
export async function loadReferences(root: string): Promise<References> {
  return await loadReferencesAt(join(root, "data", "fetched"));
}

/** `dir`（`data/fetched` に当たる場所）から読む。1つでもファイルが無ければ `available` を false にして返す。 */
async function loadReferencesAt(dir: string): Promise<References> {
  const texts: string[] = [];
  for (const file of REFERENCE_FILES) {
    const path = join(dir, file);
    const value = await readJsonIfPresent(path);
    if (value === undefined) {
      return { texts: [], available: false };
    }
    const before = texts.length;
    collectStrings(value, texts);
    if (texts.length === before) {
      throw new Error(`${file} has no texts`);
    }
  }
  return { texts, available: true };
}

/** `path` のJSONを読む。ファイルが無ければ `undefined`。 */
async function readJsonIfPresent(path: string): Promise<unknown> {
  let bytes: Uint8Array;
  try {
    bytes = await readFile(path);
  } catch (error) {
    if (isMissingFile(error)) {
      return undefined;
    }
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
  const text = decodeUtf8(bytes);
  if (text === undefined) {
    throw new Error(`cannot read ${path}: invalid UTF-8`);
  }
  return parseJson(text, path);
}

/** `cards.json` のルート。 */
function cardRoot(value: unknown, path: string): Record<string, unknown> {
  if (!isRecord(value)) {
    throw new Error(`cannot read the card data ${path}: the root is not an object`);
  }
  return value;
}

/** `card_details` の1枚分。 */
interface CardDetail {
  readonly id: number;
  readonly baseId: number;
  readonly name: string;
  readonly styles: readonly string[];
}

/** `card_details` の欄。 */
function cardDetails(root: Record<string, unknown>, path: string): readonly CardDetail[] {
  const details = root["card_details"];
  if (!isRecord(details)) {
    throw new Error(`cannot read the card data ${path}: card_details is not an object`);
  }
  const out: CardDetail[] = [];
  for (const [key, entry] of Object.entries(details)) {
    if (!isRecord(entry)) {
      throw new Error(`cannot read the card data ${path}: card_details[${key}] is not an object`);
    }
    const common = entry["common"];
    if (!isRecord(common)) {
      throw new Error(
        `cannot read the card data ${path}: card_details[${key}].common is not an object`,
      );
    }
    const name = common["name"];
    if (typeof name !== "string") {
      throw new Error(`cannot read the card data ${path}: card_details[${key}].common.name`);
    }
    const id = numberField(common["card_id"], path, `card_details[${key}].common.card_id`);
    const base = common["base_card_id"];
    const baseId = typeof base === "number" ? base : id;
    out.push({ id, baseId, name, styles: styleNames(entry["style_card_list"], path, key) });
  }
  return out;
}

/** スタイルの名前。 */
function styleNames(value: unknown, path: string, key: string): readonly string[] {
  if (value === undefined) {
    return [];
  }
  if (!Array.isArray(value)) {
    throw new Error(`cannot read the card data ${path}: card_details[${key}].style_card_list`);
  }
  const names: string[] = [];
  for (const style of value) {
    if (!isRecord(style)) {
      throw new Error(`cannot read the card data ${path}: card_details[${key}].style_card_list`);
    }
    const name = style["name"];
    if (typeof name !== "string") {
      throw new Error(
        `cannot read the card data ${path}: card_details[${key}].style_card_list[].name`,
      );
    }
    names.push(name);
  }
  return names;
}

/** クレスト・結晶・アクセラレートの欄。 */
interface SpecificEffect {
  readonly id: number;
  readonly kind: number;
}

/** `specific_effect_card_info` の欄。 */
function specificEffects(root: Record<string, unknown>): readonly SpecificEffect[] {
  const info = root["specific_effect_card_info"];
  if (!isRecord(info)) {
    return [];
  }
  const out: SpecificEffect[] = [];
  for (const [key, entry] of Object.entries(info)) {
    if (!isRecord(entry)) {
      continue;
    }
    const kind = entry["specific_effect_type"];
    if (typeof kind !== "number") {
      continue;
    }
    const id = Number(key);
    if (!Number.isInteger(id)) {
      continue;
    }
    out.push({ id, kind });
  }
  return out;
}

/** カードIDごとの名前（本体とスタイル、再録の印刷ID、派生の形）。 */
function cardNames(
  details: readonly CardDetail[],
  specific: readonly SpecificEffect[],
): Map<number, readonly string[]> {
  const baseNames = new Map<number, readonly string[]>();
  for (const detail of details) {
    if (detail.baseId === detail.id) {
      baseNames.set(detail.id, [detail.name, ...detail.styles]);
    }
  }
  const names = new Map<number, readonly string[]>();
  for (const detail of details) {
    const base = baseNames.get(detail.baseId);
    names.set(detail.id, base ?? [detail.name, ...detail.styles]);
  }
  for (const effect of specific) {
    const prefix = specificPrefix(effect.kind);
    if (prefix === undefined || effect.id % 10 !== 2) {
      continue;
    }
    const parent = baseNames.get(effect.id - 2);
    if (parent === undefined || parent.length === 0) {
      continue;
    }
    names.set(effect.id, [`${prefix}：${parent[0] ?? ""}`]);
  }
  return names;
}

/** `specific_effect_type` の名前。信仰（4）と知らない形は `undefined`。 */
function specificPrefix(kind: number): string | undefined {
  switch (kind) {
    case 1:
      return "クレスト";
    case 2:
      return "結晶";
    case 3:
      return "アクセラレート";
    default:
      return undefined;
  }
}

/** 名前の一覧。カードIDの順（Rust の `BTreeMap` と同じ並び）。 */
function namesInOrder(names: ReadonlyMap<number, readonly string[]>): readonly string[] {
  const ids = [...names.keys()].toSorted((a, b) => a - b);
  const out: string[] = [];
  for (const id of ids) {
    const list = names.get(id);
    if (list !== undefined) {
      out.push(...list);
    }
  }
  return out;
}

/** `keys` のどれかという名前の欄の中のすべての文字列。 */
function collectUnderKeys(value: unknown, keys: readonly string[], out: string[]): void {
  if (Array.isArray(value)) {
    for (const item of value) {
      collectUnderKeys(item, keys, out);
    }
    return;
  }
  if (!isRecord(value)) {
    return;
  }
  for (const [name, item] of Object.entries(value)) {
    if (keys.includes(name)) {
      collectStrings(item, out);
    } else {
      collectUnderKeys(item, keys, out);
    }
  }
}

/** 値の中のすべての文字列。 */
function collectStrings(value: unknown, out: string[]): void {
  if (typeof value === "string") {
    if (value.length > 0) {
      out.push(value);
    }
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      collectStrings(item, out);
    }
    return;
  }
  if (isRecord(value)) {
    for (const item of Object.values(value)) {
      collectStrings(item, out);
    }
  }
}

/** 数字の欄。 */
function numberField(value: unknown, path: string, where: string): number {
  if (typeof value !== "number" || !Number.isInteger(value)) {
    throw new Error(`cannot read the card data ${path}: ${where} is not a number`);
  }
  return value;
}

/** UTF-8として読む。不正なバイトがあれば `undefined`。BOMは残す。 */
function decodeUtf8(bytes: Uint8Array): string | undefined {
  try {
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
  } catch {
    return undefined;
  }
}

/** ファイルをUTF-8として厳密に読む。 */
async function readUtf8(path: string): Promise<string> {
  let bytes: Uint8Array;
  try {
    bytes = await readFile(path);
  } catch (error) {
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
  const text = decodeUtf8(bytes);
  if (text === undefined) {
    throw new Error(`cannot read ${path}: invalid UTF-8`);
  }
  return text;
}

// --- カードIDテーブル --------------------------------------------------------

/** 印の行に書くコストとスタッツ。カードID（再録の印刷IDも含む）→ 文。 */
export type Stats = ReadonlyMap<number, string>;

/** ビルドのカードIDテーブルを読む。壊れた行は行番号つきのエラーにする。 */
export async function loadStats(root: string): Promise<Stats> {
  const tablePath = join(root, "crates", "cards", "card_id_table.txt");
  const printingsPath = join(root, "crates", "cards", "card_printings.txt");
  const tableText = await readUtf8(tablePath);
  const printingsText = await readUtf8(printingsPath);
  return parseStats(tableText, printingsText);
}

/** 表の2つの文字列を読む。 */
export function parseStats(tableText: string, printingsText: string): Stats {
  const cards = new Map<number, string>();
  let lastId: number | undefined;
  const cardLines = textLines(tableText);
  for (let index = 0; index < cardLines.length; index += 1) {
    const lineNumber = index + 1;
    const fields = asciiWords(cardLines[index] ?? "");
    if (fields.length < 9) {
      throw new Error(
        `card_id_table.txt line ${lineNumber}: a card needs at least 9 columns, found ${fields.length}`,
      );
    }
    const id = parseU32(fields[0] ?? "", "card_id_table.txt", lineNumber, "id");
    if (lastId === id) {
      throw new Error(`card_id_table.txt line ${lineNumber}: card ${id} appears twice`);
    }
    if (lastId !== undefined && id < lastId) {
      throw new Error(
        `card_id_table.txt line ${lineNumber}: card ${id} comes after card ${lastId}; the ids must be ascending`,
      );
    }
    lastId = id;
    const token = parseU32(fields[1] ?? "", "card_id_table.txt", lineNumber, "token");
    if (token !== 0 && token !== 1) {
      throw new Error(`card_id_table.txt line ${lineNumber}: token is ${token}, not 0 or 1`);
    }
    const classNumber = parseU32(fields[2] ?? "", "card_id_table.txt", lineNumber, "class");
    if (classNumber > 7) {
      throw new Error(`card_id_table.txt line ${lineNumber}: unknown class ${classNumber}`);
    }
    const kind = parseU32(fields[3] ?? "", "card_id_table.txt", lineNumber, "kind");
    if (kind > 3) {
      throw new Error(`card_id_table.txt line ${lineNumber}: unknown kind ${kind}`);
    }
    const cost = parseU32(fields[4] ?? "", "card_id_table.txt", lineNumber, "cost");
    if (cost > 255) {
      throw new Error(`card_id_table.txt line ${lineNumber}: cost ${cost} exceeds u8`);
    }
    const atk = parseI32(fields[5] ?? "", "card_id_table.txt", lineNumber, "atk");
    const life = parseI32(fields[6] ?? "", "card_id_table.txt", lineNumber, "life");
    parseU32(fields[7] ?? "", "card_id_table.txt", lineNumber, "tribes");
    parseU32(fields[8] ?? "", "card_id_table.txt", lineNumber, "faith_link");
    for (const field of fields.slice(9)) {
      parseU32(field, "card_id_table.txt", lineNumber, "alt_forms");
    }
    cards.set(id, statsOf(kind, cost, atk, life));
  }
  if (!tableText.endsWith("\n")) {
    throw new Error("card_id_table.txt: the last line must end with a newline");
  }

  const stats = new Map<number, string>(cards);
  let lastPrinting: number | undefined;
  const printingLines = textLines(printingsText);
  for (let index = 0; index < printingLines.length; index += 1) {
    const lineNumber = index + 1;
    const fields = asciiWords(printingLines[index] ?? "");
    if (fields.length !== 3) {
      throw new Error(
        `card_printings.txt line ${lineNumber}: a printing needs 3 columns, found ${fields.length}`,
      );
    }
    const id = parseU32(fields[0] ?? "", "card_printings.txt", lineNumber, "printing_id");
    if (lastPrinting === id) {
      throw new Error(`card_printings.txt line ${lineNumber}: printing ${id} appears twice`);
    }
    if (lastPrinting !== undefined && id < lastPrinting) {
      throw new Error(
        `card_printings.txt line ${lineNumber}: printing ${id} comes after printing ${lastPrinting}; the ids must be ascending`,
      );
    }
    lastPrinting = id;
    const card = parseU32(fields[1] ?? "", "card_printings.txt", lineNumber, "card_id");
    if (!cards.has(card)) {
      throw new Error(
        `card_printings.txt line ${lineNumber}: card ${card} is not in card_id_table.txt`,
      );
    }
    parseU32(fields[2] ?? "", "card_printings.txt", lineNumber, "card_set_id");
    const value = cards.get(card);
    if (value !== undefined) {
      stats.set(id, value);
    }
  }
  if (!printingsText.endsWith("\n")) {
    throw new Error("card_printings.txt: the last line must end with a newline");
  }
  return stats;
}

/** コストとスタッツの文（`3コスト 2/2`・`5コスト スペル`・`クレスト`）。 */
export function statsOf(kind: number, cost: number, atk: number, life: number): string {
  switch (kind) {
    case 0:
      return `${cost}コスト ${atk}/${life}`;
    case 1:
      return `${cost}コスト スペル`;
    case 2:
      return `${cost}コスト アミュレット`;
    default:
      return "クレスト";
  }
}

/** Rust の `str::lines` と同じ行（`\r\n` の `\r` を落とし、最後の改行の後の空行は作らない）。 */
export function textLines(text: string): readonly string[] {
  const lines = text.split("\n");
  if (lines.length > 0 && lines[lines.length - 1] === "") {
    lines.pop();
  }
  return lines.map((line) => (line.endsWith("\r") ? line.slice(0, -1) : line));
}

/** Rust の `split_ascii_whitespace` と同じ分け方（半角の空白・タブ・改行・復帰・改頁）。 */
export function asciiWords(line: string): readonly string[] {
  const words: string[] = [];
  let current = "";
  for (const c of line) {
    if (c === " " || c === "\t" || c === "\n" || c === "\r" || c === "\u000c") {
      if (current.length > 0) {
        words.push(current);
        current = "";
      }
    } else {
      current += c;
    }
  }
  if (current.length > 0) {
    words.push(current);
  }
  return words;
}

/** 10進の数を読む。 */
function parseDigits(text: string, file: string, line: number, column: string): string {
  if (!/^\+?[0-9]+$/u.test(text)) {
    throw new Error(`${file} line ${line}: ${column} is not a number: ${text}`);
  }
  return text.startsWith("+") ? text.slice(1) : text;
}

/** u32 の欄。 */
function parseU32(text: string, file: string, line: number, column: string): number {
  const digits = parseDigits(text, file, line, column);
  const value = Number(digits);
  if (!Number.isSafeInteger(value) || value > 0xffff_ffff) {
    throw new Error(`${file} line ${line}: ${column} is not a u32: ${text}`);
  }
  return value;
}

/** i32 の欄。 */
function parseI32(text: string, file: string, line: number, column: string): number {
  if (!/^[+-]?[0-9]+$/u.test(text)) {
    throw new Error(`${file} line ${line}: ${column} is not a number: ${text}`);
  }
  const value = Number(text);
  if (!Number.isSafeInteger(value) || value < -2_147_483_648 || value > 2_147_483_647) {
    throw new Error(`${file} line ${line}: ${column} is not an i32: ${text}`);
  }
  return value;
}

// --- 名前の部分と除外の一覧 --------------------------------------------------

/** カタカナの文字か。中黒「・」は語の区切りなので、カタカナの続きに含めない。 */
export function isKatakana(c: string): boolean {
  const code = c.codePointAt(0) ?? 0;
  return code >= 0x30a0 && code <= 0x30ff && code !== 0x30fb;
}

// 名前の部分は `『名前』(card:id)` の形でなければ公開版にそのまま残る。
// そのため検査と書き出し（`yard`）の照合は、ここの規則（`isKatakana`・`inKatakanaRun`・`nameParts`）と同じ除外の一覧を使う。

/** `text` の `index` の位置にある文字（コードポイント）。 */
export function charAt(text: string, index: number): string | undefined {
  if (index < 0 || index >= text.length) {
    return undefined;
  }
  const code = text.codePointAt(index);
  return code === undefined ? undefined : String.fromCodePoint(code);
}

/** `text` の `index` の直前にある文字（コードポイント）。 */
export function charBefore(text: string, index: number): string | undefined {
  if (index <= 0) {
    return undefined;
  }
  const last = text.charCodeAt(index - 1);
  if (last >= 0xdc00 && last <= 0xdfff && index >= 2) {
    return text.slice(index - 2, index);
  }
  return text[index - 1];
}

/** `text` の `start..end` の一致が、前か後ろでカタカナに続くか。続くものは、より長いカタカナ語の一部として数えない。 */
export function inKatakanaRun(text: string, start: number, end: number): boolean {
  const first = charAt(text, start) ?? " ";
  const last = charBefore(text, end) ?? " ";
  const before = charBefore(text, start);
  const after = charAt(text, end);
  return (
    (isKatakana(first) && before !== undefined && isKatakana(before)) ||
    (isKatakana(last) && after !== undefined && isKatakana(after))
  );
}

/** 実装とテストより先に正規の文書へ入れた `rule:`・`fact:` の一覧。 */
export const PENDING_NAMES_FILE = "ward/rules/pending-names.txt";

/** 先に書いた項目の一覧を読む。ファイルが無ければ空の一覧を返す。 */
export async function loadPendingNames(root: string): Promise<readonly string[]> {
  const path = join(root, PENDING_NAMES_FILE);
  let text: string;
  try {
    text = await readFile(path, "utf8");
  } catch (error) {
    if (isMissingFile(error)) {
      return [];
    }
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
  return parsePendingNames(text);
}

/** 空行と `#` で始まる行を除き、各行から `rule:…` か `fact:…` の名前を1件ずつ読む。 */
export function parsePendingNames(text: string): readonly string[] {
  const names: string[] = [];
  const lines = textLines(text);
  for (let index = 0; index < lines.length; index += 1) {
    const line = trimWhitespace(lines[index] ?? "");
    if (line.length === 0 || line.startsWith("#")) {
      continue;
    }
    const at = index + 1;
    if (!/^(?:rule|fact):[a-z0-9.-]+$/u.test(line)) {
      throw new Error(`${PENDING_NAMES_FILE}:${at}: write one rule or fact name per line`);
    }
    if (names.includes(line)) {
      throw new Error(`${PENDING_NAMES_FILE}:${at}: ${line} is written twice`);
    }
    names.push(line);
  }
  return names;
}

/**
 * 名前の部分として数えない語を、`(語, 理由)` の並びで読む。
 *
 * 1行に1つ、`語<タブ>理由` と書く。空行と `#` で始まる行は飛ばす。
 */
export async function loadExcludedNameParts(
  root: string,
): Promise<readonly (readonly [string, string])[]> {
  const path = join(root, EXCLUDED_NAME_PARTS_FILE);
  return parseExcludedNameParts(await readUtf8(path));
}

/**
 * 名前の部分として数えない語の一覧の本文を、`(語, 理由)` の並びで読む。
 *
 * 1行に1つ、`語<タブ>理由` と書く。空行と `#` で始まる行は飛ばす。
 */
export function parseExcludedNameParts(text: string): readonly (readonly [string, string])[] {
  const excluded: [string, string][] = [];
  const lines = textLines(text);
  for (let index = 0; index < lines.length; index += 1) {
    const line = trimEndWhitespace(lines[index] ?? "");
    if (line.length === 0 || line.startsWith("#")) {
      continue;
    }
    const at = index + 1;
    const tab = line.indexOf("\t");
    if (tab < 0) {
      throw new Error(
        `${EXCLUDED_NAME_PARTS_FILE}:${at}: write a word and a reason separated by a tab`,
      );
    }
    const word = trimWhitespace(line.slice(0, tab));
    const reason = trimWhitespace(line.slice(tab + 1));
    if (word.length === 0 || reason.length === 0) {
      throw new Error(`${EXCLUDED_NAME_PARTS_FILE}:${at}: the word or the reason is empty`);
    }
    if (excluded.some(([existing]) => existing === word)) {
      throw new Error(`${EXCLUDED_NAME_PARTS_FILE}:${at}: ${word} is written twice`);
    }
    excluded.push([word, reason]);
  }
  return excluded;
}

/**
 * カード名の「・」の後ろの部分。
 *
 * 最後の「・」より後ろだけを部分とする。前の部分（肩書きやクラスの語）は部分にしない。
 * 3文字未満の部分と、それ自身がほかのカードの全体の名前である部分は除く。`excluded` は一般の語として数えない語。
 */
export function nameParts(
  names: readonly string[],
  excluded: ReadonlySet<string>,
): readonly string[] {
  const whole = new Set(names);
  const seen = new Set<string>();
  const parts: string[] = [];
  for (const name of names) {
    const dot = name.lastIndexOf("・");
    if (dot < 0) {
      continue;
    }
    const part = name.slice(dot + "・".length);
    if (Array.from(part).length < 3 || whole.has(part) || excluded.has(part) || seen.has(part)) {
      continue;
    }
    seen.add(part);
    parts.push(part);
  }
  return parts;
}

/** 名前を長い順に並べる（同じ長さは先に出た順）。 */
export function longestFirst(names: readonly string[]): readonly string[] {
  const order = names.map((name, index) => ({ name, index }));
  order.sort((a, b) => {
    const length = Array.from(b.name).length - Array.from(a.name).length;
    return length !== 0 ? length : a.index - b.index;
  });
  return order.map((entry) => entry.name);
}
