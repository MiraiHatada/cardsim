// 検査から外す印と、その印が効く項目の範囲。
//
// 印は項目の直前の1行 `// ward-ignore refs: <理由>`。検査の名前は `refs` だけ、理由は空にしない。
// 印の行から次の項目の終わりまでが範囲になる。項目は Rust の字句の上で数えるので、コメントや文字列の中の括弧は数えない。
// TypeScript の印の読み方は `ward/commands/refs/marks.ts` が持つ。
//
// 本文が `ward-ignore` の語で始まる `//` コメントは印として読み、検査の名前が `refs` でない・`:` が無い・理由が空なら誤りにする。
// 印と項目の間には doc コメントと属性が並んでよい。
import { isWhiteSpace, trimStartWhitespace, trimWhitespace } from "./ja-style-read.ts";
import type { Lexeme } from "./rust-lex.ts";

/** 印の始まり。 */
const WARD_IGNORE = "ward-ignore";

/** 印が外す検査の名前。 */
const REFS_CHECK = "refs";

/** 印が効く項目。 */
export interface MarkedItem {
  /** 印の行（1から）。 */
  readonly line: number;
  /** 印の行の先頭（コードポイントの添え字）。 */
  readonly start: number;
  /** 項目の終わりの次（コードポイントの添え字）。 */
  readonly end: number;
  /** `refs:` の後ろの理由。 */
  readonly reason: string;
}

/** 印の誤り。 */
export interface MarkError {
  /** 印の行（1から）。 */
  readonly line: number;
  readonly message: string;
}

/** 見つけた印と、その誤り。 */
export interface Marks {
  readonly items: readonly MarkedItem[];
  readonly errors: readonly MarkError[];
}

/** 印と、それぞれが効く項目の範囲。 */
export function markedItems(source: string, lexemes: readonly Lexeme[]): Marks {
  const chars = Array.from(source);
  const starts = lineStarts(chars);
  const items: MarkedItem[] = [];
  const errors: MarkError[] = [];
  for (let index = 0; index < lexemes.length; index += 1) {
    const lexeme = lexemes[index];
    if (lexeme === undefined || lexeme.kind !== "comment") {
      continue;
    }
    const body = commentBody(lexeme.text);
    if (body === undefined || !isMarkBody(body)) {
      continue;
    }
    const reason = parseMark(body);
    if (typeof reason !== "string") {
      errors.push({ line: lexeme.line, message: reason.message });
      continue;
    }
    const range = itemRange(chars, starts, lexemes, index);
    if ("message" in range) {
      errors.push({ line: lexeme.line, message: range.message });
      continue;
    }
    items.push({ line: lexeme.line, start: range.start, end: range.end, reason });
  }
  return { items, errors };
}

/** `//` の後ろの本文。 */
function commentBody(text: string): string | undefined {
  if (!text.startsWith("//")) {
    return undefined;
  }
  return trimWhitespace(text.slice(2));
}

/** doc コメントか。`///` と `//!` を見る。 */
function isDocComment(text: string): boolean {
  return text.startsWith("///") || text.startsWith("//!");
}

/** 本文が印か。`ward-ignore` の後ろが空白か `:` か行の終わり。 */
export function isMarkBody(body: string): boolean {
  if (!body.startsWith(WARD_IGNORE)) {
    return false;
  }
  const rest = body.slice(WARD_IGNORE.length);
  return rest.length === 0 || rest.startsWith(":") || isWhiteSpace(rest[0] ?? "");
}

/** 印の本文から、検査の名前と `refs:` の後ろの理由を読む。 */
export function parseMark(body: string): string | MarkError {
  const rest = trimStartWhitespace(body.slice(WARD_IGNORE.length));
  const stop = rest.search(/[\s:]/u);
  const name = stop < 0 ? rest : rest.slice(0, stop);
  if (name !== REFS_CHECK) {
    return {
      line: 0,
      message: `the mark names the check \`${name}\`; only \`refs\` is a mark`,
    };
  }
  const after = trimStartWhitespace(stop < 0 ? "" : rest.slice(stop));
  if (!after.startsWith(":")) {
    return {
      line: 0,
      message: "the mark has no `:` after `refs`; write `ward-ignore refs: <reason>`",
    };
  }
  const reason = trimWhitespace(after.slice(1));
  if (reason.length === 0) {
    return { line: 0, message: "the mark has no reason; write it after `refs:`" };
  }
  return reason;
}

/** 印の行から、その次の項目の終わりまで。 */
function itemRange(
  chars: readonly string[],
  starts: readonly number[],
  lexemes: readonly Lexeme[],
  markIndex: number,
): { readonly start: number; readonly end: number } | { readonly message: string } {
  const mark = lexemes[markIndex];
  if (mark === undefined) {
    return { message: "no item after the mark" };
  }
  let at = markIndex + 1;
  let itemIndex: number | undefined;
  while (at < lexemes.length) {
    const lexeme = lexemes[at];
    if (lexeme === undefined) {
      break;
    }
    if (lexeme.kind === "comment") {
      if (isDocComment(lexeme.text)) {
        at += 1;
        continue;
      }
      return {
        message: `an ordinary comment is between the mark and its item (line ${lexeme.line})`,
      };
    }
    if (lexeme.kind === "code" && lexeme.text === "#") {
      const next = attributeEnd(lexemes, at);
      if (typeof next !== "number") {
        return next;
      }
      at = next;
      continue;
    }
    itemIndex = at;
    break;
  }
  if (itemIndex === undefined) {
    return { message: "no item after the mark" };
  }
  const item = lexemes[itemIndex];
  if (item === undefined) {
    return { message: "no item after the mark" };
  }
  if (item.kind === "code" && ["}", ")", "]"].includes(item.text)) {
    return { message: "no item after the mark (the enclosing block ends)" };
  }
  for (let line = mark.line + 1; line < item.line; line += 1) {
    const start = starts[line - 1] ?? 0;
    const end = starts[line] ?? chars.length;
    if (chars.slice(start, end).every(isWhiteSpace)) {
      return { message: "a blank line is between the mark and its item" };
    }
  }
  const end = itemEnd(lexemes, itemIndex);
  if (typeof end !== "number") {
    return end;
  }
  return { start: starts[mark.line - 1] ?? 0, end };
}

/** `index` の `#` から始まる属性の次の字句。 */
function attributeEnd(
  lexemes: readonly Lexeme[],
  index: number,
): number | { readonly message: string } {
  let at = index + 1;
  const bang = lexemes[at];
  if (bang !== undefined && bang.kind === "code" && bang.text === "!") {
    at += 1;
  }
  const bracket = lexemes[at];
  if (bracket === undefined || bracket.kind !== "code" || bracket.text !== "[") {
    return { message: "a `#` that is not an attribute is before the item" };
  }
  let depth = 0;
  while (at < lexemes.length) {
    const lexeme = lexemes[at];
    if (lexeme !== undefined && lexeme.kind === "code") {
      for (const c of lexeme.text) {
        if (c === "[") {
          depth += 1;
        } else if (c === "]") {
          depth -= 1;
          if (depth === 0) {
            return at + 1;
          }
        }
      }
    }
    at += 1;
  }
  return { message: "an attribute before the item does not close" };
}

/** 字句の上で項目の終わりを求める。深さ0の `;` か、閉じの `}` で終わる。 */
function itemEnd(lexemes: readonly Lexeme[], start: number): number | { readonly message: string } {
  const blockItem = isBlockItem(lexemes, start);
  let depth = 0;
  for (let index = start; index < lexemes.length; index += 1) {
    const lexeme = lexemes[index];
    if (lexeme === undefined || lexeme.kind !== "code" || isCharLiteral(lexeme.text)) {
      continue;
    }
    for (const c of lexeme.text) {
      if (c === "(" || c === "[" || c === "{") {
        depth += 1;
      } else if (c === ")" || c === "]" || c === "}") {
        depth -= 1;
        if (depth < 0) {
          return { message: "the item closes a bracket it did not open" };
        }
        if (depth === 0 && c === "}" && blockItem && !elseFollows(lexemes, index)) {
          return lexeme.end;
        }
      } else if (c === ";" && depth === 0) {
        return lexeme.end;
      }
    }
  }
  return { message: "the item after the mark does not end" };
}

/** 項目が閉じの `}` で終わるか。 */
function isBlockItem(lexemes: readonly Lexeme[], start: number): boolean {
  const code = lexemes.slice(start).filter((lexeme) => lexeme.kind === "code");
  const text = (index: number): string | undefined => code[index]?.text;
  let at = 0;
  if (text(at) === "pub") {
    at += 1;
    if (text(at) === "(") {
      let depth = 0;
      while (at < code.length) {
        const lexeme = code[at];
        if (lexeme !== undefined) {
          for (const c of lexeme.text) {
            if (c === "(") {
              depth += 1;
            } else if (c === ")") {
              depth -= 1;
            }
          }
        }
        at += 1;
        if (depth === 0) {
          break;
        }
      }
    }
  }
  while (["unsafe", "async", "default", "auto"].includes(text(at) ?? "")) {
    at += 1;
  }
  switch (text(at)) {
    case undefined:
      return false;
    case "{":
    case "if":
    case "match":
    case "loop":
    case "while":
    case "for":
    case "fn":
    case "trait":
    case "struct":
    case "enum":
    case "union":
    case "impl":
    case "mod":
    case "macro_rules":
      return true;
    case "const":
      return ["fn", "unsafe", "extern"].includes(text(at + 1) ?? "");
    case "extern":
      return text(at + 1) !== "crate";
    default:
      return false;
  }
}

/** `index` の字句の後ろの最初のコードが `else` か。 */
function elseFollows(lexemes: readonly Lexeme[], index: number): boolean {
  for (let at = index + 1; at < lexemes.length; at += 1) {
    const lexeme = lexemes[at];
    if (lexeme !== undefined && lexeme.kind === "code") {
      return lexeme.text === "else";
    }
  }
  return false;
}

/** 文字リテラルか。 */
function isCharLiteral(text: string): boolean {
  const body = text.startsWith("b") ? text.slice(1) : text;
  const chars = Array.from(body);
  return chars.length >= 3 && body.startsWith("'") && body.endsWith("'");
}

/** 行の始まりの位置（コードポイントの添え字）。 */
export function lineStarts(chars: readonly string[]): readonly number[] {
  const starts = [0];
  for (let index = 0; index < chars.length; index += 1) {
    if (chars[index] === "\n") {
      starts.push(index + 1);
    }
  }
  return starts;
}
