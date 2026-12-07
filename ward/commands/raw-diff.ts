// `pnpm ward raw-diff`：取得した一次資料の2つの版を比べる（`data/fetched` と `data/fetched/history`）。
//
// 比べるファイルは Cygames, Inc. の著作物。結果は標準出力と `--json` のファイルにだけ出し、コミットも再配布もしない。
//
// 種類：`cards`・`glossary`・`keywords`・`faq`。
// 版は `current`（`data/fetched/<kind>.json`）、history のファイルの取得日時の頭、または `.json` のパス。
//
// ```text
// pnpm ward raw-diff list [<kind>...]
// pnpm ward raw-diff diff glossary
// pnpm ward raw-diff diff cards <取得日時> current --json out.json
// ```
//
// カードの差分は数値、段の先頭のキーワード、効果文（基本と進化）、Q&A、別の形、その他に分ける。
// `--json` はカードの改訂履歴の逆パッチを書くための入力になる。
import { mkdir, readdir, readFile, stat, writeFile } from "node:fs/promises";
import { dirname, extname, join, resolve } from "node:path";
import { parseArgs } from "node:util";

import { exists } from "../lib/fs.ts";
import { describeError, isRecord, parseJson } from "../lib/json.ts";
import { compareCodePoints } from "../lib/order.ts";

/** 比べる一次資料の種類。 */
export const KINDS = ["cards", "glossary", "keywords", "faq"] as const;

/**
 * `card_details[id].common` のうち数値として報告する欄。カードの改訂履歴の逆パッチが上書きする欄。
 * 並びは出力の並び。
 */
const STAT_FIELDS: ReadonlySet<string> = new Set([
  "name",
  "cost",
  "atk",
  "life",
  "type",
  "class",
  "tribes",
  "rarity",
  "is_token",
  "is_include_rotation",
  "deck_enabled_num",
  "card_set_id",
  "base_card_id",
  "original_card_id",
  "is_starter_ability_changed",
]);

/** 効果文。差分はタグを落とした本文で報告する。 */
const TEXT_FIELDS: ReadonlySet<string> = new Set(["skill_text"]);

/** カードのQ&A。差分は前後の値の組で報告する。 */
const QA_FIELDS: ReadonlySet<string> = new Set(["questions"]);

// --- 版 ---------------------------------------------------------------------

/** 表示するパスと、実際に開くパス。 */
export interface Place {
  /** 表示するパス（リポジトリのルートからの相対、または渡されたとおりの形）。 */
  readonly shown: string;
  /** 開くパス（絶対）。 */
  readonly full: string;
}

/** 表示するパスから、開くパスとの組を作る。相対パスはルートから解く。 */
function placeAt(root: string, shown: string): Place {
  return { shown, full: resolve(root, shown) };
}

/** `data/fetched`。リポジトリのルートからの場所。 */
export function rawDir(root: string): Place {
  return placeAt(root, join("data", "fetched"));
}

/** history のファイル。 */
export interface HistoryFile {
  readonly name: string;
  readonly place: Place;
}

/** ファイル名から拡張子を除いたもの。 */
function stemOf(name: string): string {
  const extension = extname(name);
  return extension === "" ? name : name.slice(0, name.length - extension.length);
}

/** history のファイル名の取得日時の部分（拡張子と `<kind>-` を除いた残り）。 */
function stampOfFile(kind: string, name: string): string {
  return Array.from(stemOf(name))
    .slice(Array.from(`${kind}-`).length)
    .join("");
}

/** `history/<kind>-<取得日時>.json` を名前の順に返す。history を読めなければ空。 */
export async function historyFiles(kind: string, raw: Place): Promise<readonly HistoryFile[]> {
  const directory = join(raw.full, "history");
  let names: string[];
  try {
    names = await readdir(directory);
  } catch {
    names = [];
  }
  const prefix = `${kind}-`;
  const files: HistoryFile[] = [];
  for (const name of names) {
    if (!name.startsWith(prefix) || extname(name).toLowerCase() !== ".json") {
      continue;
    }
    files.push({
      name,
      place: {
        shown: join(raw.shown, "history", name),
        full: join(directory, name),
      },
    });
  }
  files.sort((left, right) => compareCodePoints(left.name, right.name));
  return files;
}

/** 時刻をUTCのISO 8601にする（`+00:00`、マイクロ秒が0でなければ小数6桁）。 */
export function isoUtc(mtimeNs: bigint): string {
  // ナノ秒の整数からマイクロ秒に丸める（ちょうど半分は偶数の側）。浮動小数のミリ秒を経るとマイクロ秒の桁が丸め誤差に埋もれる。
  // 1970年より前の時刻は0にする。
  const total = Number(roundToMicros(mtimeNs < 0n ? 0n : mtimeNs));
  const seconds = Math.floor(total / 1_000_000);
  const micros = total - seconds * 1_000_000;
  const days = Math.floor(seconds / 86_400);
  const secondsOfDay = seconds - days * 86_400;
  const [year, month, day] = civilFromDays(days);
  const hour = Math.floor(secondsOfDay / 3600);
  const minute = Math.floor((secondsOfDay % 3600) / 60);
  const second = secondsOfDay % 60;
  const fraction = micros === 0 ? "" : `.${String(micros).padStart(6, "0")}`;
  return `${pad(year, 4)}-${pad(month, 2)}-${pad(day, 2)}T${pad(hour, 2)}:${pad(minute, 2)}:${pad(second, 2)}${fraction}+00:00`;
}

function pad(value: number, width: number): string {
  return String(value).padStart(width, "0");
}

/** 0以上のナノ秒をマイクロ秒に丸める。ちょうど半分は偶数の側へ。 */
function roundToMicros(nanos: bigint): bigint {
  const micros = nanos / 1000n;
  const rest = nanos % 1000n;
  if (rest > 500n || (rest === 500n && micros % 2n === 1n)) {
    return micros + 1n;
  }
  return micros;
}

/** 1970-01-01からの日数を、年・月・日に直す。 */
function civilFromDays(days: number): readonly [number, number, number] {
  const z = days + 719_468;
  const era = Math.trunc((z >= 0 ? z : z - 146_096) / 146_097);
  const dayOfEra = z - era * 146_097;
  const yearOfEra = Math.floor(
    (dayOfEra -
      Math.floor(dayOfEra / 1460) +
      Math.floor(dayOfEra / 36_524) -
      Math.floor(dayOfEra / 146_096)) /
      365,
  );
  const year = yearOfEra + era * 400;
  const dayOfYear =
    dayOfEra - (365 * yearOfEra + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100));
  const monthPosition = Math.floor((5 * dayOfYear + 2) / 153);
  const day = dayOfYear - Math.floor((153 * monthPosition + 2) / 5) + 1;
  const month = monthPosition < 10 ? monthPosition + 3 : monthPosition - 9;
  return [month <= 2 ? year + 1 : year, month, day];
}

/** ファイルの `fetched_at`。記録が無ければファイルの更新日時を使う。 */
async function fetchedAtOf(path: Place, data: unknown): Promise<string> {
  if (isRecord(data) && typeof data["fetched_at"] === "string") {
    return data["fetched_at"];
  }
  try {
    const info = await stat(path.full, { bigint: true });
    return isoUtc(info.mtimeNs);
  } catch {
    return "";
  }
}

/**
 * 版の指定をファイルに解決する。`current` は今のファイル。`.json` で終わる実在するパスはそのファイル。
 * それ以外は history のファイルの取得日時の頭。
 */
export async function resolveVersion(
  root: string,
  kind: string,
  version: string,
  raw: Place,
): Promise<Place> {
  if (version === "current") {
    return placeAt(root, join(raw.shown, `${kind}.json`));
  }
  const direct = placeAt(root, version);
  if (extname(version).toLowerCase() === ".json" && (await exists(direct.full))) {
    return direct;
  }
  const files = await historyFiles(kind, raw);
  const hits = files.filter((file) => stampOfFile(kind, file.name).startsWith(version));
  const hit = hits[0];
  if (hits.length !== 1 || hit === undefined) {
    const names = files.map((file) => file.name);
    throw new Error(
      `${kind} version ${quoted(version)} matches ${hits.length} history files; have: ${
        names.length === 0 ? "(none)" : names.join(", ")
      }`,
    );
  }
  return hit.place;
}

/** 文を1行にする（標準エラーに出す誤りは1行）。 */
function oneLine(text: string): string {
  return text.replace(/\s*[\r\n]+\s*/gu, " ");
}

/** ファイルを読めない誤り。パスと理由を添える。`detail` は呼び出し側が1行にして渡す。 */
function cannotRead(shown: string, detail: string, cause: unknown): Error {
  return new Error(`cannot read ${shown}: ${detail}`, { cause });
}

/** ファイルを読み、JSONとして返す。 */
async function load(path: Place): Promise<unknown> {
  let text: string;
  try {
    // 壊れたUTF-8を置き換え文字（`U+FFFD`）にして黙って読まないよう、厳密に読む。BOMは落とさない。
    text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(
      await readFile(path.full),
    );
  } catch (error) {
    throw cannotRead(path.shown, oneLine(describeError(error)), error);
  }
  try {
    return parseJson(text, path.shown);
  } catch (error) {
    // `parseJson` の文は先頭にパスが付く。同じパスを2度書かないように外し、`cannot read` の形にする。
    const prefix = `${path.shown}: `;
    const message = oneLine(describeError(error));
    const detail = message.startsWith(prefix) ? message.slice(prefix.length) : message;
    throw cannotRead(path.shown, detail, error);
  }
}

// --- 正規化 -----------------------------------------------------------------

/**
 * Unicode の White_Space。JavaScript の `\s` は `U+FEFF` を含み `U+0085` を含まないので、集合を明示する。
 */
const WHITESPACE =
  "[\\t\\n\\v\\f\\r \\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000]";
const WHITESPACE_CHAR = new RegExp(`^${WHITESPACE}$`, "u");
const TAGS = /<[^>]+>/gu;
const LINE_BREAKS = new RegExp(`<br${WHITESPACE}*\\/?>|<\\/p>`, "gu");
const MANY_NEWLINES = /\n{2,}/gu;
const SECTION_BREAKS = /<hr>|\n/gu;
const LEADING_KEYWORD = /^【([^】]+)】/u;

/** 文字が White_Space か。 */
function isWhitespace(char: string): boolean {
  return WHITESPACE_CHAR.test(char);
}

/** 両端の White_Space を落とす。 */
function trimWhitespace(text: string): string {
  const chars = Array.from(text);
  let start = 0;
  let end = chars.length;
  while (start < end && isWhitespace(chars[start] ?? "")) {
    start += 1;
  }
  while (end > start && isWhitespace(chars[end - 1] ?? "")) {
    end -= 1;
  }
  return chars.slice(start, end).join("");
}

/** 先頭の White_Space を落とす。 */
function trimStartWhitespace(text: string): string {
  const chars = Array.from(text);
  let start = 0;
  while (start < chars.length && isWhitespace(chars[start] ?? "")) {
    start += 1;
  }
  return chars.slice(start).join("");
}

/** HTMLのタグを落とし、実体参照を戻す。 */
export function stripTags(text: string): string {
  return htmlUnescape(text.replace(TAGS, ""));
}

/** HTMLを改行区切りのプレーンテキストにする。`<br>` と `</p>` は改行、空行は詰める。 */
export function plainHtml(text: string): string {
  let out = text.replace(LINE_BREAKS, "\n");
  out = stripTags(out);
  out = out.replace(MANY_NEWLINES, "\n");
  return trimWhitespace(out);
}

/**
 * よく出るHTMLの実体参照を戻す（`&amp;`・`&gt;`・数の参照）。知らない名前の参照はそのまま残す。
 * 参照として扱うのは、`&` と `;` の間が12文字以内のもの。
 */
export function htmlUnescape(text: string): string {
  if (!text.includes("&")) {
    return text;
  }
  const chars = Array.from(text);
  const out: string[] = [];
  let index = 0;
  while (index < chars.length) {
    const char = chars[index];
    if (char !== "&") {
      out.push(char ?? "");
      index += 1;
      continue;
    }
    let end = index + 1;
    while (end < chars.length && end - index <= 12 && chars[end] !== ";") {
      end += 1;
    }
    if (end >= chars.length || chars[end] !== ";") {
      out.push("&");
      index += 1;
      continue;
    }
    const name = chars.slice(index + 1, end).join("");
    const replacement = namedEntity(name) ?? numericEntity(name);
    if (replacement !== undefined) {
      out.push(replacement);
      index = end + 1;
    } else {
      out.push("&");
      index += 1;
    }
  }
  return out.join("");
}

function namedEntity(name: string): string | undefined {
  switch (name) {
    case "amp":
      return "&";
    case "lt":
      return "<";
    case "gt":
      return ">";
    case "quot":
      return '"';
    case "apos":
      return "'";
    case "nbsp":
      return "\u00a0";
    case "copy":
      return "©";
    case "reg":
      return "®";
    case "trade":
      return "™";
    case "hellip":
      return "…";
    case "mdash":
      return "—";
    case "ndash":
      return "–";
    case "lsquo":
      return "‘";
    case "rsquo":
      return "’";
    case "ldquo":
      return "“";
    case "rdquo":
      return "”";
    case "times":
      return "×";
    case "divide":
      return "÷";
    case "yen":
      return "¥";
    case "middot":
      return "·";
    default:
      return undefined;
  }
}

/** `&#…;` と `&#x…;` を1文字に戻す。文字にならない値（範囲の外とサロゲート）は undefined。 */
function numericEntity(name: string): string | undefined {
  let value: number;
  if (name.startsWith("#x") || name.startsWith("#X")) {
    const hex = name.slice(2);
    if (!/^\+?[0-9a-fA-F]+$/u.test(hex)) {
      return undefined;
    }
    value = Number.parseInt(hex, 16);
  } else {
    const decimal = name.startsWith("#") ? name.slice(1) : "";
    if (!/^\+?[0-9]+$/u.test(decimal)) {
      return undefined;
    }
    value = Number.parseInt(decimal, 10);
  }
  if (value > 0x10_ffff || (value >= 0xd800 && value <= 0xdfff)) {
    return undefined;
  }
  return String.fromCodePoint(value);
}

/** カード1枚ぶんの正規化。`common`・`evo`・`styles`。 */
function cardEntry(details: unknown): Record<string, unknown> {
  return {
    common: recordField(details, "common") ?? {},
    evo: recordField(details, "evo") ?? {},
    styles: arrayField(details, "style_card_list") ?? [],
  };
}

function recordField(value: unknown, key: string): Record<string, unknown> | undefined {
  if (!isRecord(value)) {
    return undefined;
  }
  const child = value[key];
  return isRecord(child) ? child : undefined;
}

function arrayField(value: unknown, key: string): readonly unknown[] | undefined {
  if (!isRecord(value)) {
    return undefined;
  }
  const child = value[key];
  return Array.isArray(child) ? child : undefined;
}

/**
 * IDまたは語をキーとする、差分比較用の辞書へ正規化する。
 * ここではキーの並びをそろえない。並べ替えるのは出力（`render`・`diffJson`・`entriesJson`）の側。
 */
export function entries(kind: string, data: unknown): Map<string, unknown> {
  const out = new Map<string, unknown>();
  if (kind === "glossary" || kind === "keywords") {
    const key = kind === "glossary" ? "glossary_list" : "ability_key_word_list";
    const list = arrayField(data, key);
    if (list === undefined) {
      throw new Error(`${kind}: no ${key}`);
    }
    for (const entry of list) {
      if (!isRecord(entry) || typeof entry["title"] !== "string") {
        throw new Error(`${kind}: an entry has no title`);
      }
      out.set(entry["title"], entry["text"] ?? null);
    }
    return out;
  }
  if (kind === "faq") {
    const list = arrayField(data, "contents");
    if (list === undefined) {
      throw new Error("faq: no contents");
    }
    for (const entry of list) {
      if (!isRecord(entry) || typeof entry["id"] !== "string") {
        throw new Error("faq: an entry has no id");
      }
      const answer = typeof entry["answer"] === "string" ? plainHtml(entry["answer"]) : "";
      out.set(entry["id"], {
        question: entry["question"] ?? null,
        answer,
        // 欄が無いときだけ空の並び。明示の null は null のまま比べる。
        categories: Object.hasOwn(entry, "categories") ? entry["categories"] : [],
        revisedAt: entry["revisedAt"] ?? null,
      });
    }
    return out;
  }
  if (kind === "cards") {
    const details = recordField(data, "card_details");
    if (details === undefined) {
      throw new Error("cards: no card_details");
    }
    for (const [id, detail] of Object.entries(details)) {
      out.set(`card ${id}`, cardEntry(detail));
    }
    const forms = recordField(data, "specific_effect_card_info");
    if (forms !== undefined) {
      for (const [key, info] of Object.entries(forms)) {
        out.set(`form ${key}`, info);
      }
    }
    return out;
  }
  throw new Error(`unknown kind: ${kind}`);
}

/**
 * 各段の先頭に並ぶ【…】を、現れる順で集める。段は `<hr>` と改行で分ける。
 * 【ファンファーレ】のような誘発も残す。人のための下書きで、パーサーではない。
 */
export function leadingKeywords(markup: string): readonly string[] {
  const out: string[] = [];
  for (const section of markup.split(SECTION_BREAKS)) {
    let rest = trimWhitespace(stripTags(section));
    for (;;) {
      const found = LEADING_KEYWORD.exec(rest);
      if (found === null) {
        break;
      }
      out.push(found[1] ?? "");
      rest = trimStartWhitespace(rest.slice(found[0].length));
    }
  }
  return out;
}

/** キーワードの多重集合の差。増えた分を `+`（新の順）、続けて消えた分を `-`（旧の順）で並べる。 */
export function keywordDelta(
  old: readonly string[],
  updated: readonly string[],
): readonly string[] {
  const remainingOld = [...old];
  const remainingNew = [...updated];
  const out: string[] = [];
  for (const keyword of updated) {
    const index = remainingOld.indexOf(keyword);
    if (index >= 0) {
      remainingOld.splice(index, 1);
    } else {
      out.push(`+${keyword}`);
    }
  }
  for (const keyword of old) {
    const index = remainingNew.indexOf(keyword);
    if (index >= 0) {
      remainingNew.splice(index, 1);
    } else {
      out.push(`-${keyword}`);
    }
  }
  return out;
}

// --- 差分 -------------------------------------------------------------------

/** 並びを保つJSONの値。 */
export type Json = null | boolean | number | string | readonly Json[] | JsonObject;

/** 並びを保つJSONのオブジェクト。 */
export class JsonObject {
  readonly entries: readonly (readonly [string, Json])[];

  constructor(fields: readonly (readonly [string, Json])[]) {
    this.entries = fields;
  }
}

/** 読んだ値から、出力の順を持つJSONを作る。オブジェクトの欄は名前の順。 */
export function toJson(value: unknown): Json {
  if (typeof value === "string" || typeof value === "boolean") {
    return value;
  }
  if (typeof value === "number") {
    return value;
  }
  if (value === null) {
    return null;
  }
  if (Array.isArray(value)) {
    return value.map((item: unknown) => toJson(item));
  }
  if (isRecord(value)) {
    // 読んだ欄の並びは入力の書き方で変わるので、出力は名前の順に固定する。
    const fields = Object.entries(value)
      .map(([key, child]) => [key, toJson(child)] as const)
      .toSorted((left, right) => compareCodePoints(left[0], right[0]));
    return new JsonObject(fields);
  }
  throw new Error("the value is not JSON");
}

/** カード1枚の変更。数値・キーワード・文面・Q&A・その他に分ける。 */
export function cardChanges(old: unknown, updated: unknown): readonly (readonly [string, Json])[] {
  const oldCommon = recordField(old, "common") ?? {};
  const newCommon = recordField(updated, "common") ?? {};
  const oldEvo = recordField(old, "evo") ?? {};
  const newEvo = recordField(updated, "evo") ?? {};
  const parts: (readonly [string, Json])[] = [];

  const stats: (readonly [string, Json])[] = [];
  for (const field of STAT_FIELDS) {
    const before = oldCommon[field] ?? null;
    const after = newCommon[field] ?? null;
    if (!deepEqual(before, after)) {
      stats.push([field, [toJson(before), toJson(after)]]);
    }
  }
  if (stats.length > 0) {
    parts.push(["stats", new JsonObject(stats)]);
  }

  const keywords: (readonly [string, Json])[] = [];
  const texts: (readonly [string, Json])[] = [];
  for (const [side, oldSide, newSide] of [
    ["common", oldCommon, newCommon],
    ["evo", oldEvo, newEvo],
  ] as const) {
    const before = skillText(oldSide);
    const after = skillText(newSide);
    if (before !== after) {
      texts.push([side, [stripTags(before), stripTags(after)]]);
      const delta = keywordDelta(leadingKeywords(before), leadingKeywords(after));
      if (delta.length > 0) {
        keywords.push([side, [...delta]]);
      }
    }
  }
  if (keywords.length > 0) {
    parts.push(["keywords", new JsonObject(keywords)]);
  }
  if (texts.length > 0) {
    parts.push(["texts", new JsonObject(texts)]);
  }

  const oldQuestions = oldCommon["questions"] ?? null;
  const newQuestions = newCommon["questions"] ?? null;
  if (!deepEqual(oldQuestions, newQuestions)) {
    parts.push(["qa", [toJson(emptyIfNull(oldQuestions)), toJson(emptyIfNull(newQuestions))]]);
  }

  // 上のどれでもない欄（絵・声・フレーバーなど）は、ルールではないので値ではなく欄の名前だけを報告する。
  const other: string[] = [];
  for (const field of new Set([...Object.keys(oldCommon), ...Object.keys(newCommon)])) {
    if (STAT_FIELDS.has(field) || TEXT_FIELDS.has(field) || QA_FIELDS.has(field)) {
      continue;
    }
    if (!deepEqual(oldCommon[field] ?? null, newCommon[field] ?? null)) {
      other.push(`common.${field}`);
    }
  }
  for (const field of new Set([...Object.keys(oldEvo), ...Object.keys(newEvo)])) {
    if (TEXT_FIELDS.has(field)) {
      continue;
    }
    if (!deepEqual(oldEvo[field] ?? null, newEvo[field] ?? null)) {
      other.push(`evo.${field}`);
    }
  }
  const oldStyles = isRecord(old) ? (old["styles"] ?? null) : null;
  const newStyles = isRecord(updated) ? (updated["styles"] ?? null) : null;
  if (!deepEqual(oldStyles, newStyles)) {
    other.push("style_card_list");
  }
  if (other.length > 0) {
    parts.push(["other", other.toSorted(compareCodePoints)]);
  }
  return parts;
}

function skillText(object: Record<string, unknown>): string {
  const text = object["skill_text"];
  return typeof text === "string" ? text : "";
}

function emptyIfNull(value: unknown): unknown {
  return value === null ? [] : value;
}

/** 差分。`added`・`removed`・`changed` のキーの並びはそろえない（出力の側で並べ替える）。 */
export interface Diff {
  readonly kind: string;
  readonly added: ReadonlyMap<string, unknown>;
  readonly removed: ReadonlyMap<string, unknown>;
  readonly changed: ReadonlyMap<string, readonly (readonly [string, Json])[]>;
  old: string;
  new: string;
}

/** 2つの版の差分を作る。 */
export function diffEntries(kind: string, oldData: unknown, updatedData: unknown): Diff {
  const old = entries(kind, oldData);
  const updated = entries(kind, updatedData);
  const added = new Map<string, unknown>();
  const removed = new Map<string, unknown>();
  const changed = new Map<string, readonly (readonly [string, Json])[]>();
  for (const [key, value] of updated) {
    if (!old.has(key)) {
      added.set(key, value);
    }
  }
  for (const [key, value] of old) {
    if (!updated.has(key)) {
      removed.set(key, value);
    }
  }
  for (const [key, oldValue] of old) {
    if (!updated.has(key)) {
      continue;
    }
    const newValue = updated.get(key);
    if (deepEqual(oldValue, newValue)) {
      continue;
    }
    let parts: readonly (readonly [string, Json])[];
    if (kind === "cards" && key.startsWith("card ")) {
      parts = cardChanges(oldValue, newValue);
    } else if (kind === "faq") {
      const fields: (readonly [string, Json])[] = [];
      for (const field of ["question", "answer", "categories", "revisedAt"]) {
        const before = fieldOrNull(oldValue, field);
        const after = fieldOrNull(newValue, field);
        if (!deepEqual(before, after)) {
          fields.push([field, [toJson(before), toJson(after)]]);
        }
      }
      parts = fields;
    } else if (isRecord(oldValue)) {
      const newObject = isRecord(newValue) ? newValue : {};
      const fields: (readonly [string, Json])[] = [];
      for (const field of new Set([...Object.keys(oldValue), ...Object.keys(newObject)])) {
        const before = oldValue[field] ?? null;
        const after = newObject[field] ?? null;
        if (!deepEqual(before, after)) {
          fields.push([field, [toJson(before), toJson(after)]]);
        }
      }
      parts = fields.toSorted((left, right) => compareCodePoints(left[0], right[0]));
    } else {
      parts = [["text", [toJson(oldValue), toJson(newValue)]]];
    }
    if (parts.length > 0) {
      changed.set(key, parts);
    }
  }
  return { kind, added, removed, changed, old: "", new: "" };
}

/** オブジェクトの欄。無ければ null。 */
function fieldOrNull(value: unknown, key: string): unknown {
  return isRecord(value) ? (value[key] ?? null) : null;
}

/** JSONの値の等値判定。オブジェクトの欄の並びは無視する。 */
export function deepEqual(left: unknown, right: unknown): boolean {
  if (left === right) {
    return true;
  }
  if (Array.isArray(left) && Array.isArray(right)) {
    if (left.length !== right.length) {
      return false;
    }
    return left.every((item, index) => deepEqual(item, right[index]));
  }
  if (isRecord(left) && isRecord(right)) {
    const leftKeys = Object.keys(left);
    if (leftKeys.length !== Object.keys(right).length) {
      return false;
    }
    return leftKeys.every((key) => Object.hasOwn(right, key) && deepEqual(left[key], right[key]));
  }
  return false;
}

// --- 報告 -------------------------------------------------------------------

/** 差分の見出しに付ける名前。 */
export function label(kind: string, key: string, record: unknown): string {
  if (kind === "cards" && key.startsWith("card ")) {
    const common = recordField(record, "common");
    const name = common === undefined ? undefined : common["name"];
    return `${key} ${typeof name === "string" ? name : ""}`;
  }
  if (kind === "cards") {
    const type = isRecord(record) ? record["specific_effect_type"] : undefined;
    return `${key} (type ${type === undefined ? "None" : displayValue(type)})`;
  }
  if (kind === "faq") {
    const question = isRecord(record) ? record["question"] : undefined;
    return `${key} ${truncate(typeof question === "string" ? question : "", 60)}`;
  }
  return key;
}

/** 文字（コードポイント）で切る。 */
function truncate(text: string, limit: number): string {
  return Array.from(text).slice(0, limit).join("");
}

/**
 * 値を文字列にする。文字列はそのまま、null は `None`、真偽値は `True`・`False`、数はそのまま、それ以外はコンパクトなJSON。差分の見出しに出す。
 */
export function displayValue(value: unknown): string {
  if (typeof value === "string") {
    return value;
  }
  if (value === null) {
    return "None";
  }
  if (value === true) {
    return "True";
  }
  if (value === false) {
    return "False";
  }
  if (typeof value === "number") {
    return String(value);
  }
  return compact(toJson(value));
}

/** 値を1行の文字列にする。文字列はそのまま、それ以外はコンパクトなJSON。改行は ` / ` にする。 */
function show(json: Json): string {
  const text = typeof json === "string" ? json : compact(json);
  return text.replaceAll("\n", " / ");
}

/** JSONの並びか。 */
function isJsonArray(value: Json): value is readonly Json[] {
  return Array.isArray(value);
}

/** 値の組（前・後）。2つでなければ undefined。 */
function pairOf(value: Json): readonly [Json, Json] | undefined {
  if (!isJsonArray(value) || value.length !== 2) {
    return undefined;
  }
  const before = value[0];
  const after = value[1];
  if (before === undefined || after === undefined) {
    return undefined;
  }
  return [before, after];
}

/** 差分の報告。 */
export function render(
  diff: Diff,
  oldName: string,
  newName: string,
  newEntries: ReadonlyMap<string, unknown>,
): string {
  const lines: string[] = [];
  lines.push(`== ${diff.kind}: ${oldName} -> ${newName} ==`);
  lines.push(
    `added ${diff.added.size} / removed ${diff.removed.size} / changed ${diff.changed.size}`,
  );
  for (const [title, group] of [
    ["added", diff.added],
    ["removed", diff.removed],
  ] as const) {
    for (const key of sortedKeys(group)) {
      lines.push(`[${title}] ${label(diff.kind, key, group.get(key))}`);
    }
  }
  for (const key of sortedKeys(diff.changed)) {
    const parts = diff.changed.get(key) ?? [];
    lines.push(`[changed] ${label(diff.kind, key, newEntries.get(key))}`);
    for (const [part, value] of parts) {
      if (part === "stats") {
        if (!(value instanceof JsonObject)) {
          continue;
        }
        const shown: string[] = [];
        for (const [field, pair] of value.entries) {
          const shownPair = pairOf(pair);
          if (shownPair === undefined) {
            shown.push(field);
          } else {
            shown.push(`${field} ${show(shownPair[0])} -> ${show(shownPair[1])}`);
          }
        }
        lines.push(`  stats: ${shown.join(", ")}`);
      } else if (part === "keywords") {
        if (!(value instanceof JsonObject)) {
          continue;
        }
        for (const [side, delta] of value.entries) {
          if (!isJsonArray(delta)) {
            continue;
          }
          const words = delta.map((word) => (typeof word === "string" ? word : compact(word)));
          lines.push(`  keywords(${side}): ${words.join(" ")}`);
        }
      } else if (part === "texts") {
        if (!(value instanceof JsonObject)) {
          continue;
        }
        for (const [side, pair] of value.entries) {
          const shownPair = pairOf(pair);
          if (shownPair === undefined) {
            continue;
          }
          lines.push(`  text(${side}) before: ${show(shownPair[0])}`);
          lines.push(`  text(${side}) after: ${show(shownPair[1])}`);
        }
      } else if (part === "other") {
        if (!isJsonArray(value)) {
          continue;
        }
        const names = value.map((item) => (typeof item === "string" ? item : compact(item)));
        lines.push(`  other: ${names.join(", ")}`);
      } else {
        const shownPair = pairOf(value);
        if (shownPair === undefined) {
          continue;
        }
        lines.push(`  ${part} before: ${show(shownPair[0])}`);
        lines.push(`  ${part} after: ${show(shownPair[1])}`);
      }
    }
  }
  return `${lines.join("\n")}\n`;
}

function sortedKeys<T>(map: ReadonlyMap<string, T>): readonly string[] {
  return [...map.keys()].toSorted(compareCodePoints);
}

/** 差分のJSON。 */
export function diffJson(diff: Diff): Json {
  return new JsonObject([
    ["kind", diff.kind],
    ["added", entriesJson(diff.added)],
    ["removed", entriesJson(diff.removed)],
    [
      "changed",
      new JsonObject(
        sortedKeys(diff.changed).map(
          (key) => [key, new JsonObject(diff.changed.get(key) ?? [])] as const,
        ),
      ),
    ],
    ["old", diff.old],
    ["new", diff.new],
  ]);
}

/** 辞書のJSON。キーは名前の順。 */
export function entriesJson(entriesMap: ReadonlyMap<string, unknown>): Json {
  return new JsonObject(
    sortedKeys(entriesMap).map((key) => [key, toJson(entriesMap.get(key))] as const),
  );
}

/**
 * JSONの字下げ1の形。区切りは `,` と `: `、非ASCIIはそのまま、0x20未満の制御文字は `\n` などの短い形か `\u00xx` にエスケープする。
 */
export function pretty(json: Json, indent: number): string {
  if (typeof json === "string") {
    return jsonString(json);
  }
  if (typeof json === "boolean") {
    return json ? "true" : "false";
  }
  if (typeof json === "number") {
    return String(json);
  }
  if (json === null) {
    return "null";
  }
  const spaces = " ".repeat(indent);
  if (json instanceof JsonObject) {
    if (json.entries.length === 0) {
      return "{}";
    }
    const fields = json.entries.map(
      ([key, value]) => `${spaces} ${jsonString(key)}: ${pretty(value, indent + 1)}`,
    );
    return `{\n${fields.join(",\n")}\n${spaces}}`;
  }
  if (json.length === 0) {
    return "[]";
  }
  const items = json.map((item) => `${spaces} ${pretty(item, indent + 1)}`);
  return `[\n${items.join(",\n")}\n${spaces}]`;
}

/** JSONのコンパクトな形。区切りは `, ` と `: `。 */
export function compact(json: Json): string {
  if (typeof json === "string") {
    return jsonString(json);
  }
  if (typeof json === "boolean") {
    return json ? "true" : "false";
  }
  if (typeof json === "number") {
    return String(json);
  }
  if (json === null) {
    return "null";
  }
  if (json instanceof JsonObject) {
    return `{${json.entries.map(([key, value]) => `${jsonString(key)}: ${compact(value)}`).join(", ")}}`;
  }
  return `[${json.map(compact).join(", ")}]`;
}

/** JSONの文字列。`"` と `\`、制御文字をエスケープする。 */
export function jsonString(text: string): string {
  let out = '"';
  for (const char of text) {
    const code = char.codePointAt(0) ?? 0;
    switch (char) {
      case '"':
        out += '\\"';
        break;
      case "\\":
        out += "\\\\";
        break;
      case "\n":
        out += "\\n";
        break;
      case "\r":
        out += "\\r";
        break;
      case "\t":
        out += "\\t";
        break;
      case "\b":
        out += "\\b";
        break;
      case "\f":
        out += "\\f";
        break;
      default:
        out += code < 0x20 ? `\\u${code.toString(16).padStart(4, "0")}` : char;
    }
  }
  return `${out}"`;
}

/**
 * 文字列を引用符で囲む。ふだんは `'` で、`'` を含み `"` を含まない文字列は `"` で囲む。
 * `\`・改行（LFとCR）・タブと、囲みに使う引用符をエスケープする。
 */
export function quoted(text: string): string {
  const hasSingle = text.includes("'");
  const hasDouble = text.includes('"');
  const quote = hasSingle && !hasDouble ? '"' : "'";
  let out = quote;
  for (const char of text) {
    switch (char) {
      case "\\":
        out += "\\\\";
        break;
      case "\n":
        out += "\\n";
        break;
      case "\r":
        out += "\\r";
        break;
      case "\t":
        out += "\\t";
        break;
      default:
        if (char === quote) {
          out += "\\";
        }
        out += char;
    }
  }
  return `${out}${quote}`;
}

// --- コマンド ---------------------------------------------------------------

/** `diff` の引数。 */
interface DiffArguments {
  readonly kind: string;
  readonly old: string | undefined;
  readonly new: string | undefined;
  readonly json: string | undefined;
}

/** `diff` の引数を読む。誤りは標準エラーに出す文字列で返す。 */
function parseDiffArguments(args: readonly string[]): DiffArguments | string {
  let parsed;
  try {
    parsed = parseArgs({
      args: [...args],
      options: { json: { type: "string" } },
      allowPositionals: true,
      strict: true,
    });
  } catch (error) {
    return describeError(error);
  }
  const [kind, old, updated, extra] = parsed.positionals;
  if (kind === undefined) {
    return "a kind is required";
  }
  if (extra !== undefined) {
    return `unexpected argument: ${extra}`;
  }
  if (!isKind(kind)) {
    return `unknown kind: ${kind}`;
  }
  return { kind, old, new: updated, json: parsed.values.json };
}

/** `list` の引数を読む。誤りは標準エラーに出す文字列で返す。 */
function parseListArguments(args: readonly string[]): readonly string[] | string {
  let parsed;
  try {
    parsed = parseArgs({ args: [...args], options: {}, allowPositionals: true, strict: true });
  } catch (error) {
    return describeError(error);
  }
  for (const kind of parsed.positionals) {
    if (!isKind(kind)) {
      return `unknown kind: ${kind}`;
    }
  }
  return parsed.positionals;
}

function isKind(value: string): value is (typeof KINDS)[number] {
  return KINDS.some((kind) => kind === value);
}

/** 版のファイルの一覧を標準出力に書く。途中で読めなくても、そこまでの行は残るよう1行ずつ書く。 */
async function listVersions(root: string, kinds: readonly string[], raw: Place): Promise<void> {
  for (const kind of kinds) {
    console.log(`${kind}:`);
    for (const file of await historyFiles(kind, raw)) {
      console.log(`  ${stampOfFile(kind, file.name)}`);
    }
    const current = placeAt(root, join(raw.shown, `${kind}.json`));
    if (await exists(current.full)) {
      const data = await load(current);
      console.log(`  current (${await fetchedAtOf(current, data)})`);
    }
  }
}

/** 2つの版を比べ、報告とJSONを出す。 */
async function diffVersions(root: string, options: DiffArguments, raw: Place): Promise<void> {
  const oldPath =
    options.old === undefined
      ? await newestHistory(options.kind, raw)
      : await resolveVersion(root, options.kind, options.old, raw);
  const newPath = await resolveVersion(root, options.kind, options.new ?? "current", raw);
  const oldData = await load(oldPath);
  const newData = await load(newPath);
  const diff = diffEntries(options.kind, oldData, newData);
  diff.old = await fetchedAtOf(oldPath, oldData);
  diff.new = await fetchedAtOf(newPath, newData);
  const text = render(diff, diff.old, diff.new, entries(options.kind, newData));
  if (options.json !== undefined) {
    await writeReport(root, options.json, pretty(diffJson(diff), 0));
  }
  process.stdout.write(text);
}

/** history の最新の版。無ければエラー。 */
export async function newestHistory(kind: string, raw: Place): Promise<Place> {
  const files = await historyFiles(kind, raw);
  const latest = files[files.length - 1];
  if (latest === undefined) {
    throw new Error(`no history for ${kind}`);
  }
  return latest.place;
}

/** 報告をLFで書く。 */
async function writeReport(root: string, shown: string, text: string): Promise<void> {
  try {
    const full = resolve(root, shown);
    // 書き先の `out/` などは追跡しないので、無ければ親ディレクトリから作る。
    await mkdir(dirname(full), { recursive: true });
    await writeFile(full, text);
  } catch (error) {
    throw new Error(`cannot write ${shown}: ${describeError(error)}`, { cause: error });
  }
}

/** `raw-diff` のサブコマンドを回す。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const [subcommand, ...rest] = args;
  const raw = rawDir(root);
  if (subcommand === "list") {
    const kinds = parseListArguments(rest);
    if (typeof kinds === "string") {
      console.error(kinds);
      return 2;
    }
    try {
      await listVersions(root, kinds.length === 0 ? KINDS : kinds, raw);
      return 0;
    } catch (error) {
      console.error(describeError(error));
      return 1;
    }
  }
  if (subcommand === "diff") {
    const options = parseDiffArguments(rest);
    if (typeof options === "string") {
      console.error(options);
      return 2;
    }
    try {
      await diffVersions(root, options, raw);
      return 0;
    } catch (error) {
      console.error(describeError(error));
      return 1;
    }
  }
  if (subcommand === undefined) {
    console.error("a subcommand is required: list or diff");
    return 2;
  }
  console.error(`unknown raw-diff command: ${subcommand}`);
  return 2;
}
