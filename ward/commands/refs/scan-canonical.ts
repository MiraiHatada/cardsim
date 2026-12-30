// 正規の文書の走査：項目の名前の定義と引用、内部への参照、カード名、[検証不能] の理由の表。
// 公開版の形には内部のノートが無いので、理由の表は確かめない。

import { readFile, stat } from "node:fs/promises";
import { join } from "node:path";

import { mapLimit } from "../../lib/parallel.ts";
import { trimStartWhitespace } from "../../lib/ja-style-read.ts";
import type { NameMatcher } from "./check-cards.ts";
import { textLines } from "./data.ts";
import type { Loader } from "./load.ts";
import { CANONICAL_AREA, type Patterns } from "./patterns.ts";
import type { Shape } from "./refs.ts";
import type { Results } from "./report.ts";
import type { Words } from "./words-read.ts";

/** `[検証不能]` の状態の名前。 */
const UNVERIFIABLE_STATE = "[検証不能]";

// --- 2・3：正規の文書 ---------------------------------------------------------

/** 正規の文書を数え、定義された名前を返す。 */
export async function scanCanonical(
  root: string,
  loader: Loader,
  canonical: readonly string[],
  patterns: Patterns,
  matcher: NameMatcher,
  results: Results,
): Promise<Map<string, string>> {
  const defined = new Map<string, string>();
  const loaded = await mapLimit(canonical, 32, async (document) => {
    try {
      const found = await stat(join(root, document));
      if (!found.isFile()) {
        return undefined;
      }
    } catch {
      return undefined;
    }
    return await loader.view(document).codeAnalysis();
  });
  for (let index = 0; index < canonical.length; index += 1) {
    const document = canonical[index] ?? "";
    const source = loaded[index];
    if (source === undefined) {
      results.failures.push(`canonical document missing: ${document}`);
      continue;
    }
    const lines = source.lines();
    for (let lineIndex = 0; lineIndex < lines.length; lineIndex += 1) {
      const line = lines[lineIndex] ?? "";
      const at = `${document}:${lineIndex + 1}`;
      let skip = 0;
      const definition = patterns.definition(line);
      if (definition !== undefined) {
        const [kind, name] = definition;
        if (kind === "rule" && stateOf(line) === UNVERIFIABLE_STATE) {
          results.unverifiable.push([name, at]);
        }
        const key = `${kind}:${name}`;
        const first = defined.get(key);
        if (first !== undefined) {
          results.failures.push(`name defined twice: [${key}] at ${first} and ${at}`);
        } else {
          defined.set(key, at);
        }
        skip = 1;
      } else if (trimStartWhitespace(line).startsWith(`- ${UNVERIFIABLE_STATE}`)) {
        // 名前の無い行は理由の表と結べない。
        results.failures.push(`a ${UNVERIFIABLE_STATE} line without an item name: ${at}`);
      }
      for (const [kind, name] of patterns.anchorRefs(line).slice(skip)) {
        results.refs.push([at, `${kind}:${name}`, false]);
      }
      for (const kind of patterns.lineReferenceKinds(line)) {
        results.failures.push(`internal reference (${kind}) in a canonical document: ${at}`);
      }
      for (const [start, id] of patterns.cardPairs(line)) {
        results.pairs.push({ at, before: line.slice(0, start), id });
      }
      const bare = matcher.hits(patterns, line);
      if (bare.length > 0) {
        results.nameCounts.add(CANONICAL_AREA, 1);
        results.nameHits.push({
          at,
          area: `name:${CANONICAL_AREA}`,
          text: bare.join(", "),
        });
      }
      if (patterns.doubleCornerBrackets(line)) {
        results.failures.push(`double corner brackets outside a card name: ${at}`);
      }
      if (patterns.oldCardPair.test(line)) {
        results.failures.push(`card id without card: (write 『name』(card:id)): ${at}`);
      }
    }
  }
  return defined;
}

/** 項目の行の、名前の後ろの状態（`[公式]`・`[検証不能]` など）。無ければ `undefined`。 */
function stateOf(line: string): string | undefined {
  const bracket = line.indexOf("]");
  if (bracket < 0) {
    return undefined;
  }
  const rest = trimStartWhitespace(line.slice(bracket + 1));
  const end = rest.indexOf("]");
  if (end < 0) {
    return undefined;
  }
  return rest.slice(0, end + 1);
}

// --- 9：[検証不能] の項目と理由の表 -------------------------------------------

/** 正規の文書の `[検証不能]` の項目と、内部のノートの理由の表の項目が一対一か。 */
export async function unverifiableFailures(
  root: string,
  shape: Shape,
  words: Words | undefined,
  items: readonly (readonly [string, string])[],
): Promise<readonly string[]> {
  if (shape === "public" || words === undefined) {
    // 公開版には内部のノートが無い。
    return [];
  }
  let notes: string;
  try {
    // ward-ignore refs: 検査が読む表の場所
    const bytes = await readFile(join(root, words.internalDirectory, "rules-notes.md"));
    notes = new TextDecoder("utf-8", { fatal: false, ignoreBOM: true }).decode(bytes);
  } catch {
    return [`the table of ${UNVERIFIABLE_STATE} is missing`];
  }
  return tableFailures(items, notes);
}

/** 理由の表の項目の名前。`[検証不能]` の見出しの節の表だけを見る。 */
function reasonNames(notes: string): readonly string[] {
  const names: string[] = [];
  let inSection = false;
  for (const line of textLines(notes)) {
    if (trimStartWhitespace(line).startsWith("## ")) {
      inSection = line.includes(UNVERIFIABLE_STATE);
      continue;
    }
    if (!inSection || !line.startsWith("|")) {
      continue;
    }
    const rest = trimStartWhitespace(line.slice(1));
    if (!rest.startsWith("`")) {
      continue;
    }
    const close = rest.indexOf("`", 1);
    if (close < 0) {
      continue;
    }
    const name = rest.slice(1, close);
    if (!/^[a-z0-9][a-z0-9.-]*$/u.test(name)) {
      continue;
    }
    const after = trimStartWhitespace(rest.slice(close + 1));
    if (after.startsWith("|")) {
      names.push(name);
    }
  }
  return names;
}

/** `[検証不能]` の項目と表の項目の、片方にしか無い名前。両方向に確かめる。 */
function tableFailures(
  items: readonly (readonly [string, string])[],
  notes: string,
): readonly string[] {
  const reasons = reasonNames(notes);
  const named = new Set(items.map(([name]) => name));
  const listed = new Set(reasons);
  const failures: string[] = [];
  for (const [name, at] of items) {
    if (!listed.has(name)) {
      failures.push(
        `a ${UNVERIFIABLE_STATE} item without a reason in the table: [rule:${name}] at ${at}`,
      );
    }
  }
  const seen = new Set<string>();
  for (const name of reasons) {
    if (seen.has(name)) {
      failures.push(`a reason is in the table twice: [rule:${name}]`);
    }
    seen.add(name);
    if (!named.has(name)) {
      failures.push(`a reason in the table without a ${UNVERIFIABLE_STATE} item: [rule:${name}]`);
    }
  }
  return failures;
}
