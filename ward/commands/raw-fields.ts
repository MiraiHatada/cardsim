// `pnpm ward raw-fields`：取得したJSONの欄をパスごとに数える。
//
// 新しい弾のたびに、どの欄がどれだけあり、どんな値を取るかを数え直すための道具。
// カードIDのような数字だけのキーは `*` に、配列の要素は `[]` にまとめる。
// 文字列の値は16文字までに切り、長い文面をそのまま出さない。
import { mkdir, readFile, realpath, writeFile } from "node:fs/promises";
import { dirname } from "node:path";
import { parseArgs } from "node:util";

import { startCommand } from "../lib/arguments.ts";
import { describeError, isRecord, parseJson } from "../lib/json.ts";
import { compareCodePoints } from "../lib/order.ts";
import { UsageError } from "../lib/usage.ts";

/** 値の一覧を出す上限。これを超えたら数値は最小と最大、文字列は長さの範囲を出す。 */
const VALUE_LIMIT = 16;
/** 文字列の値を切る長さ。 */
const TEXT_LIMIT = 16;

/** パスごとの集計。 */
export interface Field {
  /** そのパスの値が出た回数。 */
  count: number;
  /** 値の型ごとの回数（`object`・`array`・`string`・`number`・`bool`・`null`）。 */
  readonly types: Map<string, number>;
  /** スカラーの異なる値とその回数。キーは型を付けて正規化した値。 */
  readonly values: Map<string, number>;
  /** 数値の最小と最大。 */
  numberRange: [number, number] | undefined;
  /** 文字列の長さの最小と最大。 */
  stringLengths: [number, number] | undefined;
}

/** 表に出す値とその回数。 */
interface ShownValue {
  readonly value: string;
  readonly count: number;
}

/** 引数。 */
interface Arguments {
  readonly source: string;
  readonly json: string | undefined;
}

/** 使い方。 */
const USAGE = "usage: pnpm ward raw-fields <file> [--json <out>]";

/** 引数を読み、JSONを数える。 */
export async function run(_root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { values: ["--json"], positionals: true }, USAGE);
  if (start !== undefined) {
    return start;
  }
  try {
    const options = parseArguments(args);
    if (options.json !== undefined && (await pathIsSame(options.json, options.source))) {
      console.error("--json must not name the file being counted");
      return 2;
    }
    const data = await load(options.source);
    const fields = collectFields(data);
    const total = [...fields.values()].reduce((sum, field) => sum + field.count, 0);
    const lines = [
      `# ${options.source}`,
      `# fields ${fields.size} / values ${total}`,
      writeTable(fields),
    ];
    console.log(lines.join("\n"));
    if (options.json !== undefined) {
      await writeJson(options.source, fields, options.json);
    }
    return 0;
  } catch (error) {
    if (error instanceof UsageError) {
      console.error(error.message);
      if (error.usage !== undefined) {
        console.error(error.usage);
      }
      return 2;
    }
    console.error(describeError(error));
    return 1;
  }
}

/** 引数を読む。誤りは `UsageError` を投げる。 */
function parseArguments(args: readonly string[]): Arguments {
  let positionals: string[];
  let json: string | undefined;
  try {
    const parsed = parseArgs({
      args,
      options: { json: { type: "string" } },
      allowPositionals: true,
      strict: true,
    });
    positionals = parsed.positionals;
    json = parsed.values.json;
  } catch (error) {
    throw new UsageError(describeError(error));
  }
  const source = positionals[0];
  if (source === undefined) {
    throw new UsageError("a JSON file is required");
  }
  if (positionals.length > 1) {
    throw new UsageError(`unknown argument: ${positionals[1] ?? ""}`);
  }
  return { source, json };
}

/** 同じファイルか。無いファイルは同じではない（出力先はまだ無いことが多い）。 */
async function pathIsSame(a: string, b: string): Promise<boolean> {
  try {
    return (await realpath(a)) === (await realpath(b));
  } catch {
    return false;
  }
}

/** JSONを読み、値を `unknown` として返す。 */
async function load(path: string): Promise<unknown> {
  let text: string;
  try {
    text = await readFile(path, "utf8");
  } catch (error) {
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
  // 読めないJSONの誤りには、`parseJson` がパスを添える。
  return parseJson(text, path);
}

// --- 集計 -------------------------------------------------------------------

/** JSONをたどり、パスごとの集計を返す。 */
export function collectFields(data: unknown): Map<string, Field> {
  const fields = new Map<string, Field>();
  if (isRecord(data)) {
    for (const [key, value] of Object.entries(data)) {
      walk(value, normalizeKey(key), fields);
    }
  } else {
    walk(data, "$", fields);
  }
  return fields;
}

/** 値1つを、パス `path` の集計へ足す。 */
function walk(value: unknown, path: string, fields: Map<string, Field>): void {
  const field = fieldFor(fields, path);
  field.count += 1;
  increment(field.types, typeName(value));
  if (Array.isArray(value)) {
    const elementPath = `${path}[]`;
    if (value.length === 0) {
      // 空の配列でも、その配列に要素のパスがあることを出す。
      fieldFor(fields, elementPath);
    } else {
      for (const child of value) {
        walk(child, elementPath, fields);
      }
    }
    return;
  }
  if (isRecord(value)) {
    for (const [key, child] of Object.entries(value)) {
      walk(child, `${path}.${normalizeKey(key)}`, fields);
    }
    return;
  }
  if (typeof value === "string") {
    addValue(field, `s:${value}`);
    const length = Array.from(value).length;
    field.stringLengths =
      field.stringLengths === undefined
        ? [length, length]
        : [Math.min(field.stringLengths[0], length), Math.max(field.stringLengths[1], length)];
    return;
  }
  if (typeof value === "number") {
    addValue(field, `n:${String(value)}`);
    field.numberRange =
      field.numberRange === undefined
        ? [value, value]
        : [Math.min(field.numberRange[0], value), Math.max(field.numberRange[1], value)];
    return;
  }
  if (typeof value === "boolean") {
    addValue(field, `b:${String(value)}`);
    return;
  }
  addValue(field, "z:null");
}

/** パスの集計を取り出す。無ければ作る。 */
function fieldFor(fields: Map<string, Field>, path: string): Field {
  const found = fields.get(path);
  if (found !== undefined) {
    return found;
  }
  const field: Field = {
    count: 0,
    types: new Map(),
    values: new Map(),
    numberRange: undefined,
    stringLengths: undefined,
  };
  fields.set(path, field);
  return field;
}

function increment(counts: Map<string, number>, key: string): void {
  counts.set(key, (counts.get(key) ?? 0) + 1);
}

function addValue(field: Field, key: string): void {
  increment(field.values, key);
}

/** 数字だけのキー（カードIDなど）は `*` にまとめる。 */
function normalizeKey(key: string): string {
  return /^[0-9]+$/u.test(key) ? "*" : key;
}

function typeName(value: unknown): string {
  if (Array.isArray(value)) {
    return "array";
  }
  if (isRecord(value)) {
    return "object";
  }
  if (typeof value === "string") {
    return "string";
  }
  if (typeof value === "number") {
    return "number";
  }
  if (typeof value === "boolean") {
    return "bool";
  }
  return "null";
}

/** パスの親。`a.b` の親は `a`、`a[]` の親は `a`。最上位のパスに親は無く、回数は1として扱う。 */
function parentPath(path: string): string | undefined {
  if (path.endsWith("[]")) {
    return path.slice(0, -2);
  }
  const index = path.lastIndexOf(".");
  return index < 0 ? undefined : path.slice(0, index);
}

/** 親のパスの回数。最上位は1。 */
function parentCount(path: string, fields: Map<string, Field>): number {
  const parent = parentPath(path);
  return parent === undefined ? 1 : (fields.get(parent)?.count ?? 1);
}

// --- 表示 -------------------------------------------------------------------

/**
 * 小数1桁にする。ちょうど半分の値は偶数の側へ丸める（Rust の `{:.1}` と同じ）。
 * `toFixed` は0から遠い側へ丸めるので、そのままでは `6.25` が `6.3` になる。
 */
export function formatTenths(value: number): string {
  // 小数1桁のちょうど半分を2進で正確に表せるのは、4倍すると奇数になる値だけ。`0.05` は表せず、正確には半分より大きい。
  // 4倍は誤差なく計算できるので、それで見分ける。割合は0以上。
  const quarters = value * 4;
  if (Number.isInteger(quarters) && quarters % 2 === 1) {
    const lower = Math.floor(value * 10);
    const even = lower % 2 === 0 ? lower : lower + 1;
    return (even / 10).toFixed(1);
  }
  return value.toFixed(1);
}

/** 表を書く。 */
export function writeTable(fields: Map<string, Field>): string {
  const lines = ["path\tcount\tparent\tratio\ttypes\tdistinct\tvalues"];
  for (const [path, field] of sortedEntries(fields)) {
    const parent = parentCount(path, fields);
    const ratio = parent === 0 ? "-" : `${formatTenths((field.count / parent) * 100)}%`;
    const types = sortedEntries(field.types)
      .map(([name, count]) => `${name} ${count}`)
      .join(", ");
    lines.push(
      `${path}\t${field.count}\t${parent}\t${ratio}\t${types}\t${field.values.size}\t${valueSummary(field)}`,
    );
  }
  return lines.join("\n");
}

/** 値の一覧を、型ごとの自然な順（数値は数の順、文字列は辞書順）で返す。 */
function sortedValues(field: Field): readonly ShownValue[] {
  const values: {
    rank: number;
    number: number;
    text: string;
    key: string;
    shown: string;
    count: number;
  }[] = [];
  for (const [key, count] of field.values) {
    const kind = key.slice(0, 2);
    const value = key.slice(2);
    const rank = kind === "z:" ? 0 : kind === "b:" ? 1 : kind === "n:" ? 2 : 3;
    values.push({
      rank,
      number: numberOrZero(value),
      text: kind === "s:" ? value : "",
      key,
      shown: displayValue(key),
      count,
    });
  }
  const sorted = values.toSorted((a, b) => {
    if (a.rank !== b.rank) {
      return a.rank - b.rank;
    }
    const byNumber = totalCmp(a.number, b.number);
    if (byNumber !== 0) {
      return byNumber;
    }
    const byText = compareCodePoints(a.text, b.text);
    if (byText !== 0) {
      return byText;
    }
    // 元の順は `BTreeMap` のキーの順。同じ値の並びを保つ。
    return compareCodePoints(a.key, b.key);
  });
  return sorted.map(({ shown, count }) => ({ value: shown, count }));
}

/** 値の一覧か、値が多いときの範囲。 */
function valueSummary(field: Field): string {
  if (field.values.size <= VALUE_LIMIT) {
    return sortedValues(field)
      .map(({ value, count }) => `${value}=${count}`)
      .join(" ");
  }
  const parts: string[] = [];
  if (field.numberRange !== undefined) {
    parts.push(`number ${numberText(field.numberRange[0])}..${numberText(field.numberRange[1])}`);
  }
  if (field.stringLengths !== undefined) {
    parts.push(`string len ${field.stringLengths[0]}..${field.stringLengths[1]}`);
  }
  return parts.length === 0 ? "-" : parts.join(", ");
}

/** 集計のキーから、表示する値を作る。文字列は16文字までに切る。 */
function displayValue(key: string): string {
  const kind = key.slice(0, 2);
  const value = key.slice(2);
  const shown = kind === "s:" ? truncate(value) : kind === "n:" || kind === "b:" ? value : "null";
  return escape(shown);
}

function truncate(text: string): string {
  const chars = Array.from(text);
  if (chars.length <= TEXT_LIMIT) {
    return text;
  }
  return `${chars.slice(0, TEXT_LIMIT).join("")}…`;
}

/** 表の1行に収めるため、改行とタブを逃がす。 */
function escape(text: string): string {
  return text
    .replaceAll("\\", "\\\\")
    .replaceAll("\n", "\\n")
    .replaceAll("\r", "\\r")
    .replaceAll("\t", "\\t");
}

function numberText(value: number): string {
  return String(value);
}

/** `f64::total_cmp` と同じ順。JSONの数は有限。 */
function totalCmp(a: number, b: number): number {
  if (a < b) {
    return -1;
  }
  if (a > b) {
    return 1;
  }
  if (a === 0 && b === 0) {
    const aNegative = Object.is(a, -0);
    const bNegative = Object.is(b, -0);
    if (aNegative !== bNegative) {
      return aNegative ? -1 : 1;
    }
  }
  return 0;
}

function numberOrZero(text: string): number {
  const value = Number(text);
  return Number.isFinite(value) ? value : 0;
}

// --- JSON -------------------------------------------------------------------

/** パスごとのJSON。欄の並びは出力の形。 */
export interface FieldJson {
  readonly count: number;
  readonly distinct: number;
  readonly number_max?: number;
  readonly number_min?: number;
  readonly parent: number;
  readonly path: string;
  readonly ratio: number | null;
  readonly string_length_max?: number;
  readonly string_length_min?: number;
  readonly types: Record<string, number>;
  readonly values?: readonly { readonly count: number; readonly value: string }[];
}

/** 書き出す文書。 */
export interface FieldsDocument {
  /** パスごとの集計。名前の順。 */
  readonly fields: readonly FieldJson[];
  /** 数えたJSONのパス。 */
  readonly source: string;
}

/** JSONの出力を書く。 */
export async function writeJson(
  source: string,
  fields: Map<string, Field>,
  path: string,
): Promise<void> {
  const parent = dirname(path);
  if (parent !== "." && parent !== "") {
    try {
      await mkdir(parent, { recursive: true });
    } catch (error) {
      throw new Error(`cannot make ${parent}: ${describeError(error)}`, { cause: error });
    }
  }
  const text = `${JSON.stringify(document(source, fields), null, 2)}\n`;
  try {
    await writeFile(path, text);
  } catch (error) {
    throw new Error(`cannot write ${path}: ${describeError(error)}`, { cause: error });
  }
}

/** 書き出す文書。キーの順は辞書順（Rust の `BTreeMap` と同じ）。 */
function document(source: string, fields: Map<string, Field>): FieldsDocument {
  return {
    fields: [...sortedEntries(fields)].map(([name, field]) => fieldJson(name, field, fields)),
    source,
  };
}

/** パスごとのJSON。 */
export function fieldJson(name: string, field: Field, fields: Map<string, Field>): FieldJson {
  const parent = parentCount(name, fields);
  return {
    count: field.count,
    distinct: field.values.size,
    ...(field.numberRange === undefined
      ? {}
      : { number_max: field.numberRange[1], number_min: field.numberRange[0] }),
    parent,
    path: name,
    ratio: parent === 0 ? null : field.count / parent,
    ...(field.stringLengths === undefined
      ? {}
      : { string_length_max: field.stringLengths[1], string_length_min: field.stringLengths[0] }),
    types: Object.fromEntries(sortedEntries(field.types)),
    ...(field.values.size <= VALUE_LIMIT
      ? { values: sortedValues(field).map(({ value, count }) => ({ count, value })) }
      : {}),
  };
}

/** 名前の順の (名前, 値) の並び。 */
function sortedEntries<T>(map: ReadonlyMap<string, T>): readonly (readonly [string, T])[] {
  return [...map.entries()].toSorted((a, b) => compareCodePoints(a[0], b[0]));
}
