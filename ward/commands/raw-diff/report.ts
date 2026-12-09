// 差分を人向けの報告とJSONにし、JSONの値を文字列に書く。
import { isRecord } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { JsonObject, recordField, toJson, type Diff, type Json } from "./diff.ts";

// --- 報告 -------------------------------------------------------------------

/**
 * 値を文字列にする。JSONの綴りで書く（文字列は引用符で囲み、`null`・`true`・`false` はそのまま）。差分の見出しに出す。
 */
export function displayValue(value: unknown): string {
  if (typeof value === "string") {
    return jsonString(value);
  }
  if (value === null) {
    return "null";
  }
  if (typeof value === "boolean") {
    return value ? "true" : "false";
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

/** 差分の見出しに付ける名前。 */
export function label(kind: string, key: string, record: unknown): string {
  if (kind === "cards" && key.startsWith("card ")) {
    const common = recordField(record, "common");
    const name = common === undefined ? undefined : common["name"];
    return `${key} ${typeof name === "string" ? name : ""}`;
  }
  if (kind === "cards") {
    const type = isRecord(record) ? record["specific_effect_type"] : undefined;
    return `${key} (type ${type === undefined ? "null" : displayValue(type)})`;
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
        for (const [field, pair] of value.entries) {
          const shownPair = pairOf(pair);
          if (shownPair === undefined) {
            lines.push(`  stats ${field}`);
          } else {
            lines.push(`  stats ${field}: ${show(shownPair[0])} -> ${show(shownPair[1])}`);
          }
        }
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
        for (const item of value) {
          lines.push(`  other ${typeof item === "string" ? item : compact(item)}`);
        }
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
 * JSONの字下げ2の形。区切りは `,` と `: `、非ASCIIはそのまま、0x20未満の制御文字は `\n` などの短い形か `\u00xx` にエスケープする。
 */
export function pretty(json: Json): string {
  return JSON.stringify(json, null, 2);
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
