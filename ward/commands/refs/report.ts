// `refs` の数えた結果と、区分ごとの件数から作る報告。
// 区分は出会った順に並べ、報告の順を保つ。

import type { Cards, References } from "./data.ts";
import type { Hit, Pair } from "./load.ts";
import type { Options, Shape } from "./refs.ts";

/** 区分ごとの件数。並びは出会った順（報告の順を保つ）。 */
export class AreaCount {
  private readonly order: string[] = [];
  private readonly counts = new Map<string, number>();

  ensure(area: string): void {
    if (!this.counts.has(area)) {
      this.order.push(area);
      this.counts.set(area, 0);
    }
  }

  add(area: string, count: number): void {
    this.ensure(area);
    this.counts.set(area, (this.counts.get(area) ?? 0) + count);
  }

  total(): number {
    let total = 0;
    for (const count of this.counts.values()) {
      total += count;
    }
    return total;
  }

  areas(): number {
    return this.counts.size;
  }

  /** 件数が1以上の区分を、出会った順に。 */
  nonzero(): readonly (readonly [string, number])[] {
    const out: [string, number][] = [];
    for (const area of this.order) {
      const count = this.counts.get(area) ?? 0;
      if (count > 0) {
        out.push([area, count]);
      }
    }
    return out;
  }
}

/** 数えた結果。 */
export class Results {
  readonly counts = new AreaCount();
  readonly copyCounts = new AreaCount();
  readonly referenceCopyCounts = new AreaCount();
  readonly nameCounts = new AreaCount();
  readonly stringNameCounts = new AreaCount();
  readonly hits: Hit[] = [];
  readonly copyHits: Hit[] = [];
  readonly referenceCopyHits: Hit[] = [];
  readonly nameHits: Hit[] = [];
  readonly stringNameHits: Hit[] = [];
  /** 引用の位置、項目名、テストからの引用かどうか。 */
  readonly refs: [string, string, boolean][] = [];
  readonly pairs: Pair[] = [];
  readonly unverifiable: [string, string][] = [];
  readonly failures: string[] = [];
  defined = 0;
}

// --- 件数と報告 --------------------------------------------------------------

/** 区分ごとの件数が1以上なら、それぞれを失敗にする。片付けの上限は無い。 */
export function strict(results: Results): readonly string[] {
  const failures: string[] = [];
  const check = (counts: AreaCount, prefix: string, message: string): void => {
    for (const [area, count] of counts.nonzero()) {
      failures.push(`${message}: ${prefix}${area} ${count} (see --list)`);
    }
  };
  check(results.counts, "", "internal references");
  check(results.copyCounts, "copy:", "copies of official text");
  check(results.referenceCopyCounts, "reference:", "copies of the glossary, keywords or FAQ");
  check(results.nameCounts, "name:", "card names outside 『name』(card:id)");
  check(results.stringNameCounts, "string-name:", "card names in string literals");
  return failures;
}

/** 報告の1行目に添える、`(card:id)` の検査の範囲。実際に確かめたことだけを書く。 */
function pairNote(shape: Shape, cardsAvailable: boolean): string {
  if (shape === "development") {
    return cardsAvailable
      ? ""
      : " (no cards.json: only checked that a 『name』 comes before each (card:id))";
  }
  return cardsAvailable
    ? " (public shape: checked that each id is in the data; no names to check)"
    : " (public shape, no cards.json: nothing checked about the pairs)";
}

/** `--list` の1行。`ファイル:行: [区分] 断片` の形で、区分は末尾の要約と同じ語にする。 */
function listLine(hit: Hit, note = ""): string {
  return `${hit.at}: [${hit.area}] ${hit.text}${note}`;
}

/** 報告を組み立て、終了コードを返す。 */
export function renderReport(
  options: Options,
  shape: Shape,
  results: Results,
  cards: Cards,
  references: References,
): { readonly code: number; readonly lines: readonly string[] } {
  const lines: string[] = [];
  if (options.list) {
    for (const hit of results.hits) {
      lines.push(listLine(hit));
    }
    for (const hit of results.copyHits) {
      lines.push(listLine(hit));
    }
    for (const hit of results.referenceCopyHits) {
      lines.push(listLine(hit, " (shared with the glossary, keywords or FAQ)"));
    }
    for (const hit of results.nameHits) {
      lines.push(listLine(hit, " (a card name not written as 『name』(card:id))"));
    }
    for (const hit of results.stringNameHits) {
      lines.push(listLine(hit, " (card name in a string literal)"));
    }
  }
  const copyNote = cards.available
    ? ""
    : " (no cards.json: skipped the name check and the copy check against the card texts)";
  lines.push(
    `internal references: ${results.counts.total()} lines in ${results.counts.areas()} areas; ` +
      `canonical names cited ${results.refs.length}, defined ${results.defined}; ` +
      `card pairs ${results.pairs.length}${pairNote(shape, cards.available)}`,
  );
  const copyAreas = results.copyCounts.nonzero();
  const copySummary =
    copyAreas.length === 0
      ? "none"
      : copyAreas.map(([area, count]) => `copy:${area} ${count}`).join(", ");
  lines.push(
    `unmarked copies of official text: ${results.copyCounts.total()} in ${copyAreas.length} areas ` +
      `(min ${options.copyLength} chars): ${copySummary}${copyNote}`,
  );
  const referenceAreas = results.referenceCopyCounts.nonzero();
  const referenceSummary =
    referenceAreas.length === 0
      ? "none"
      : referenceAreas.map(([area, count]) => `reference:${area} ${count}`).join(", ");
  const referenceNote = references.available
    ? ""
    : " (no glossary.json, keywords.json or faq.json: skipped the copy check against the glossary, keywords and FAQ)";
  lines.push(
    `unmarked copies of the glossary, keywords or FAQ: ${results.referenceCopyCounts.total()} ` +
      `in ${referenceAreas.length} areas (min ${options.copyLength} chars): ` +
      `${referenceSummary}${referenceNote}`,
  );
  const nameAreas = results.nameCounts.nonzero();
  const nameSummary =
    nameAreas.length === 0
      ? "none"
      : nameAreas.map(([area, count]) => `name:${area} ${count}`).join(", ");
  lines.push(
    `comment and canonical-document lines with a card name outside 『name』(card:id): ` +
      `${results.nameCounts.total()} (${nameSummary})`,
  );
  const stringNameAreas = results.stringNameCounts.nonzero();
  const stringNameSummary =
    stringNameAreas.length === 0
      ? "none"
      : stringNameAreas.map(([area, count]) => `string-name:${area} ${count}`).join(", ");
  lines.push(
    `card names in string literals (the tool itself): ` +
      `${results.stringNameCounts.total()} (${stringNameSummary})`,
  );
  if (results.failures.length > 0) {
    for (const failure of results.failures) {
      lines.push(`  ${failure}`);
    }
    return { code: 1, lines };
  }
  return { code: 0, lines };
}
