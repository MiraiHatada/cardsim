// カード名と `(card:id)` の対、印の行の名前とスタッツ、`｜` で始まる続きの行の検査。
// 名前はカードデータと、スタッツはビルドのカードIDテーブルと照らす。

import { trimStartWhitespace } from "../../lib/ja-style-read.ts";
import { inKatakanaRun, nameParts, type Cards, type Stats } from "./data.ts";
import type { Pair } from "./load.ts";
import type { Patterns } from "./patterns.ts";
import type { Shape } from "./refs.ts";

/** カード名の照合。 */
export class NameMatcher {
  private readonly names: ReadonlySet<string>;
  private readonly whole: NameTrie | undefined;
  private readonly parts: NameTrie | undefined;

  private constructor(
    names: ReadonlySet<string>,
    whole: NameTrie | undefined,
    parts: NameTrie | undefined,
  ) {
    this.names = names;
    this.whole = whole;
    this.parts = parts;
  }

  static create(names: readonly string[], excludedParts: ReadonlySet<string>): NameMatcher {
    const seen = new Set<string>();
    const all: string[] = [];
    for (const name of names) {
      if (name.length === 0 || seen.has(name)) {
        continue;
      }
      seen.add(name);
      all.push(name);
    }
    const wholeNames = all.filter((name) => Array.from(name).length >= 3);
    const parts = [...nameParts(all, excludedParts)];
    return new NameMatcher(new Set(all), NameTrie.build(wholeNames), NameTrie.build(parts));
  }

  /** 印の外のコメントの本文にある、カード名と名前の部分。 */
  hits(patterns: Patterns, body: string): readonly string[] {
    // 『名前』(card:id) の組は正しい形なので、数える前に除く。
    const text = body.replace(patterns.cardPairName, "");
    const hits: string[] = [];
    // id の無い『カード名』。『』の中は名前そのものなので、前後のカタカナは見ない。
    for (const found of text.matchAll(patterns.cardName)) {
      const whole = found[0];
      const inner = whole.slice(1, -1);
      if (this.names.has(inner)) {
        hits.push(whole);
      }
    }
    // 『』の外にある全体の名前と、名前の部分。
    const rest = text.replace(patterns.cardName, "");
    hits.push(...this.matches(this.whole, rest));
    hits.push(...this.matches(this.parts, rest));
    return hits;
  }

  /** 文字列の中にあるカード名。`『名前』(card:id)` の形でも、文字列には書かない。 */
  namesIn(text: string): readonly string[] {
    return this.matches(this.whole, text);
  }

  /** カタカナの名前の前後にカタカナが続くものは数えない。 */
  private matches(trie: NameTrie | undefined, text: string): readonly string[] {
    if (trie === undefined) {
      return [];
    }
    const hits: string[] = [];
    for (const found of NameTrie.matches(trie, text)) {
      if (inKatakanaRun(text, found.start, found.end)) {
        continue;
      }
      hits.push(found.text);
    }
    return hits;
  }
}

/** カード名の接頭辞木。同じ位置で複数の名前が一致すれば最長のものを選ぶ。 */
class NameTrie {
  private readonly next = new Map<number, NameTrie>();
  private terminal = false;

  static build(names: readonly string[]): NameTrie | undefined {
    if (names.length === 0) {
      return undefined;
    }
    const root = new NameTrie();
    for (const name of names) {
      let node = root;
      for (const c of name) {
        const code = c.codePointAt(0) ?? 0;
        let child = node.next.get(code);
        if (child === undefined) {
          child = new NameTrie();
          node.next.set(code, child);
        }
        node = child;
      }
      node.terminal = true;
    }
    return root;
  }

  /** 左から最も早く始まる一致を探し、同じ位置では最長の一致を返す。次は一致の末尾から探す。 */
  static *matches(
    root: NameTrie,
    text: string,
  ): Generator<{
    readonly start: number;
    readonly end: number;
    readonly text: string;
  }> {
    let index = 0;
    while (index < text.length) {
      let node: NameTrie = root;
      let at = index;
      let foundEnd = -1;
      while (at < text.length) {
        const code = text.codePointAt(at);
        if (code === undefined) {
          break;
        }
        const child = node.next.get(code);
        if (child === undefined) {
          break;
        }
        at += code > 0xffff ? 2 : 1;
        node = child;
        if (node.terminal) {
          foundEnd = at;
        }
      }
      if (foundEnd >= 0) {
        yield { start: index, end: foundEnd, text: text.slice(index, foundEnd) };
        index = foundEnd;
        continue;
      }
      const code = text.codePointAt(index);
      index += code !== undefined && code > 0xffff ? 2 : 1;
    }
  }
}

// --- 4・5・6：カードの名前と id の対、印の行 ----------------------------------

/** `『名前』(card:id)` の対をカードデータと照らす。 */
export function checkPairs(shape: Shape, pairs: readonly Pair[], cards: Cards): readonly string[] {
  const failures: string[] = [];
  if (shape === "public") {
    // 公開版の形に名前は無い。データがあれば id の実在だけ確かめる。
    if (cards.available) {
      for (const pair of pairs) {
        if (cards.names.get(Number(pair.id)) === undefined) {
          failures.push(`id not in the data: (card:${pair.id}) at ${pair.at}`);
        }
      }
    }
    return failures;
  }
  if (cards.available) {
    for (const pair of pairs) {
      const names = cards.names.get(Number(pair.id));
      if (names === undefined) {
        failures.push(`id not in the data: (card:${pair.id}) at ${pair.at}`);
        continue;
      }
      const ok = names.some((name) => pair.before.endsWith(`『${name}』`));
      if (!ok) {
        failures.push(
          `name and id disagree: (card:${pair.id}) is 『${names[0] ?? ""}』 at ${pair.at}`,
        );
      }
    }
    return failures;
  }
  for (const pair of pairs) {
    if (!pair.before.endsWith("』")) {
      failures.push(`no 『name』 before (card:${pair.id}) at ${pair.at}`);
    }
  }
  return failures;
}

/** 5：印の行の名前とスタッツ。名前は取得したデータと、スタッツはビルドのカードIDテーブルと照らす。
 * 公開版の形では、印は `《文面:id》` だけ。 */
export function checkMarker(
  shape: Shape,
  patterns: Patterns,
  cards: Cards,
  stats: Stats,
  at: string,
  id: string,
  after: string,
  failures: string[],
): void {
  if (shape === "public") {
    if (trimStartWhitespace(after).length > 0) {
      failures.push(`text after 《文面:${id}》 in the public shape at ${at}`);
    } else if (cards.available && cards.names.get(Number(id)) === undefined) {
      failures.push(`id not in the data: 《文面:${id}》 at ${at}`);
    }
    return;
  }
  if (!after.startsWith("『")) {
    failures.push(`no 『name』 after 《文面:${id}》 at ${at}`);
    return;
  }
  // 名前の長さが分かるならそれで切る。データが無いときだけ正規表現で名前を読む。
  let matchedLength: number | undefined;
  if (cards.available) {
    const names = cards.names.get(Number(id));
    if (names === undefined) {
      failures.push(`id not in the data: 《文面:${id}》 at ${at}`);
      return;
    }
    let matched: string | undefined;
    for (const name of names) {
      const prefix = `『${name}』`;
      if (after.startsWith(prefix)) {
        matched = prefix;
        break;
      }
    }
    if (matched === undefined) {
      const shown = Array.from(after).slice(0, 40).join("");
      failures.push(
        `name and id disagree: 《文面:${id}》 is 『${names[0] ?? ""}』 at ${at} (found: ${shown})`,
      );
      return;
    }
    matchedLength = matched.length;
  }
  // 名前の後ろにコストとスタッツを書いたなら、カードIDテーブルの値と照らす。データが無くても照らせる。
  const tail =
    matchedLength !== undefined ? after.slice(matchedLength) : afterName(patterns, after);
  if (tail === undefined) {
    return;
  }
  const found = patterns.statsTail.exec(tail);
  if (found === null) {
    return;
  }
  const value = found[1];
  if (value === undefined) {
    return;
  }
  const expected = stats.get(Number(id));
  if (expected === undefined) {
    failures.push(`id not in the card ID table: 《文面:${id}》 at ${at}`);
  } else if (expected !== value) {
    failures.push(
      `stats and the card ID table disagree: 《文面:${id}》 is ${expected} at ${at} (found: ${value})`,
    );
  }
}

/** 印の行の名前の後ろ（コストとスタッツを書く所）。名前の中に `『』` が入るものも読む。
 * 入れ子は1段まで。 */
function afterName(patterns: Patterns, after: string): string | undefined {
  for (const found of after.matchAll(patterns.cardName)) {
    if (found.index === 0) {
      return after.slice(found[0].length);
    }
    return undefined;
  }
  return undefined;
}

/** 6：`｜` で始まる行。開発の形では印の行か続きの行の次だけ、公開版の形では無い。 */
export function checkContinuation(
  shape: Shape,
  previousMarked: boolean,
  at: string,
  failures: string[],
): void {
  if (shape === "development") {
    if (!previousMarked) {
      failures.push(`continuation line without a marker above: ${at}`);
    }
    return;
  }
  failures.push(`continuation line in the public shape: ${at}`);
}
