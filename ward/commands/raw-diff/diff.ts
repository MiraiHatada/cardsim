// 2つの版を正規化して比べ、カード・辞書・FAQの差分を作る。
import { isDeepStrictEqual } from "node:util";

import { isRecord } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import {
  LEADING_KEYWORD,
  SECTION_BREAKS,
  plainHtml,
  stripTags,
  trimStartWhitespace,
  trimWhitespace,
} from "./normalize.ts";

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

/** カード1枚ぶんの正規化。`common`・`evo`・`styles`。 */
function cardEntry(details: unknown): Record<string, unknown> {
  return {
    common: recordField(details, "common") ?? {},
    evo: recordField(details, "evo") ?? {},
    styles: arrayField(details, "style_card_list") ?? [],
  };
}

/** オブジェクトの欄。無ければ `undefined`。 */
export function recordField(value: unknown, key: string): Record<string, unknown> | undefined {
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

  /** `JSON.stringify` に渡す素のオブジェクト。欄の並びを保つ。 */
  toJSON(): Record<string, Json> {
    return Object.fromEntries(this.entries);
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
    if (!isDeepStrictEqual(before, after)) {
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
  if (!isDeepStrictEqual(oldQuestions, newQuestions)) {
    parts.push(["qa", [toJson(emptyIfNull(oldQuestions)), toJson(emptyIfNull(newQuestions))]]);
  }

  // 上のどれでもない欄（絵・声・フレーバーなど）は、ルールではないので値ではなく欄の名前だけを報告する。
  const other: string[] = [];
  for (const field of new Set([...Object.keys(oldCommon), ...Object.keys(newCommon)])) {
    if (STAT_FIELDS.has(field) || TEXT_FIELDS.has(field) || QA_FIELDS.has(field)) {
      continue;
    }
    if (!isDeepStrictEqual(oldCommon[field] ?? null, newCommon[field] ?? null)) {
      other.push(`common.${field}`);
    }
  }
  for (const field of new Set([...Object.keys(oldEvo), ...Object.keys(newEvo)])) {
    if (TEXT_FIELDS.has(field)) {
      continue;
    }
    if (!isDeepStrictEqual(oldEvo[field] ?? null, newEvo[field] ?? null)) {
      other.push(`evo.${field}`);
    }
  }
  const oldStyles = isRecord(old) ? (old["styles"] ?? null) : null;
  const newStyles = isRecord(updated) ? (updated["styles"] ?? null) : null;
  if (!isDeepStrictEqual(oldStyles, newStyles)) {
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
    if (isDeepStrictEqual(oldValue, newValue)) {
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
        if (!isDeepStrictEqual(before, after)) {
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
        if (!isDeepStrictEqual(before, after)) {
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
