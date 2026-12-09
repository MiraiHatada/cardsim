// `ja-style` の言語ごとのコメント・本文の読み取り。
//
// 空白の集合は、言語の組み込み（`\s`・`trim`）に任せず、このファイルの `isWhiteSpace`・`isSpaceOrTab` で決める。
// `ja-style` が保証するのはコメントの文体の決まりで、組み込みがたまたま持つ集合ではない。
import { lineFinder } from "./rust-lex.ts";

/** 行番号（1から）から、その行のコメント・本文への対応。 */
export type Prose = Map<number, string>;

/** 文字（コードポイント）の並び。添字はコードポイントで数える（サロゲートの組を1つと数える）。 */
export function charsOf(text: string): string[] {
  return Array.from(text);
}

/** `chars` の `index` から `pattern` が始まるか。 */
export function startsWith(
  chars: readonly string[],
  index: number,
  pattern: readonly string[],
): boolean {
  if (chars.length < index + pattern.length) {
    return false;
  }
  for (let offset = 0; offset < pattern.length; offset += 1) {
    if (chars[index + offset] !== pattern[offset]) {
      return false;
    }
  }
  return true;
}

/** `chars` の `from` 以降で最初に `pattern` が現れる位置。 */
export function findFrom(
  chars: readonly string[],
  from: number,
  pattern: readonly string[],
): number | undefined {
  if (pattern.length === 0 || chars.length < pattern.length) {
    return undefined;
  }
  const last = chars.length - pattern.length;
  for (let index = from; index <= last; index += 1) {
    if (startsWith(chars, index, pattern)) {
      return index;
    }
  }
  return undefined;
}

/** 半角の空白かタブか。 */
export function isSpaceOrTab(c: string): boolean {
  return c === " " || c === "\t";
}

/**
 * Unicode の White_Space の文字か。
 *
 * 前後を落とす・語に分けるときの空白。U+FEFFは字の幅を持たない印で空白ではないので含めず、U+0085は改行なので含める（JSの `\s`・`trim` はその逆）。
 */
export function isWhiteSpace(c: string): boolean {
  const code = c.codePointAt(0) ?? 0;
  return (
    (code >= 0x09 && code <= 0x0d) ||
    code === 0x20 ||
    code === 0x85 ||
    code === 0xa0 ||
    code === 0x1680 ||
    (code >= 0x2000 && code <= 0x200a) ||
    code === 0x2028 ||
    code === 0x2029 ||
    code === 0x202f ||
    code === 0x205f ||
    code === 0x3000
  );
}

/** 先頭の White_Space を落とす。 */
export function trimStartWhitespace(text: string): string {
  let index = 0;
  while (index < text.length && isWhiteSpace(text[index] ?? "")) {
    index += 1;
  }
  return text.slice(index);
}

/** 末尾の White_Space を落とす。 */
export function trimEndWhitespace(text: string): string {
  let end = text.length;
  while (end > 0 && isWhiteSpace(text[end - 1] ?? "")) {
    end -= 1;
  }
  return text.slice(0, end);
}

/** 前後の White_Space を落とす。 */
export function trimWhitespace(text: string): string {
  let end = text.length;
  while (end > 0 && isWhiteSpace(text[end - 1] ?? "")) {
    end -= 1;
  }
  let start = 0;
  while (start < end && isWhiteSpace(text[start] ?? "")) {
    start += 1;
  }
  return text.slice(start, end);
}

/** White_Space の並びで区切り、空の部分を落とす。 */
export function splitWhitespace(text: string): string[] {
  const parts: string[] = [];
  let current = "";
  for (const c of text) {
    if (isWhiteSpace(c)) {
      if (current !== "") {
        parts.push(current);
        current = "";
      }
    } else {
      current += c;
    }
  }
  if (current !== "") {
    parts.push(current);
  }
  return parts;
}

// --- Rust --------------------------------------------------------------------

interface RustState {
  inBlock: boolean;
  inString: boolean;
  /** 生文字列の中の `#` の数。生文字列の外なら `undefined`。 */
  raw: number | undefined;
}

/** Rust のコメントの本文を行ごとに読む。文字列・生文字列の中は読まない。 */
export function rustProse(lines: readonly string[]): Prose {
  const out: Prose = new Map();
  const state: RustState = { inBlock: false, inString: false, raw: undefined };
  for (let index = 0; index < lines.length; index += 1) {
    const text = rustLine(lines[index] ?? "", state);
    if (text !== "") {
      out.set(index + 1, text);
    }
  }
  return out;
}

/** 1行のコメント本文。ブロックコメント・文字列・生文字列の状態を更新する。 */
function rustLine(line: string, state: RustState): string {
  const chars = charsOf(line);
  const n = chars.length;
  let parts = "";
  let i = 0;
  while (i < n) {
    if (state.raw !== undefined) {
      const terminator = ['"', ...Array<string>(state.raw).fill("#")];
      const position = findFrom(chars, i, terminator);
      if (position === undefined) {
        return parts;
      }
      i = position + terminator.length;
      state.raw = undefined;
    } else if (state.inBlock) {
      const position = findFrom(chars, i, ["*", "/"]);
      if (position === undefined) {
        parts += chars.slice(i).join("");
        return parts;
      }
      parts += chars.slice(i, position).join("");
      i = position + 2;
      state.inBlock = false;
    } else if (state.inString) {
      const end = quotedEnd(chars, i, '"', "\\");
      if (end === undefined) {
        return parts;
      }
      i = end;
      state.inString = false;
    } else if (startsWith(chars, i, ["/", "/"])) {
      let start = i + 2;
      if (start < n && (chars[start] === "/" || chars[start] === "!")) {
        start += 1;
      }
      parts += chars.slice(start).join("");
      return parts;
    } else if (startsWith(chars, i, ["/", "*"])) {
      state.inBlock = true;
      i += 2;
    } else {
      const raw = rawString(chars, i);
      if (raw !== undefined) {
        if (raw.kind === "closed") {
          i = raw.end;
        } else {
          state.raw = raw.hashes;
          return parts;
        }
      } else if (
        chars[i] === '"' ||
        ((chars[i] === "b" || chars[i] === "c") && chars[i + 1] === '"')
      ) {
        i += chars[i] === '"' ? 1 : 2;
        state.inString = true;
      } else if (chars[i] === "'") {
        i = charLiteralEnd(chars, i);
      } else {
        i += 1;
      }
    }
  }
  return parts;
}

/** `i` から始まる生文字列（`r"…"`・`r#"…"#`、`b`・`c` の接頭辞つき）。`r#ident` は違う。 */
type RawString =
  | { readonly kind: "closed"; readonly end: number }
  | { readonly kind: "open"; readonly hashes: number };

function rawString(chars: readonly string[], i: number): RawString | undefined {
  const n = chars.length;
  let k = i;
  if (k < n && (chars[k] === "b" || chars[k] === "c")) {
    k += 1;
  }
  if (k >= n || chars[k] !== "r") {
    return undefined;
  }
  k += 1;
  let hashes = 0;
  while (k < n && chars[k] === "#") {
    hashes += 1;
    k += 1;
  }
  if (k >= n || chars[k] !== '"') {
    return undefined;
  }
  const terminator = ['"', ...Array<string>(hashes).fill("#")];
  const position = findFrom(chars, k + 1, terminator);
  return position === undefined
    ? { kind: "open", hashes }
    : { kind: "closed", end: position + terminator.length };
}

/** `i` から始まる文字列の閉じた次の位置。閉じなければ `undefined`。 */
function quotedEnd(
  chars: readonly string[],
  i: number,
  quote: string,
  escape: string,
): number | undefined {
  const n = chars.length;
  let index = i;
  while (index < n) {
    if (chars[index] === escape) {
      index += 2;
    } else if (chars[index] === quote) {
      return index + 1;
    } else {
      index += 1;
    }
  }
  return undefined;
}

/** 文字リテラルは閉じた次の位置、ライフタイムなら `'` の次の位置。 */
function charLiteralEnd(chars: readonly string[], i: number): number {
  const n = chars.length;
  const j = i + 1;
  if (j < n && chars[j] === "\\") {
    const position = findFrom(chars, j + 2, ["'"]);
    return position === undefined ? i + 1 : position + 1;
  }
  if (j + 1 < n && chars[j + 1] === "'") {
    return j + 2;
  }
  return i + 1;
}

// --- PowerShell --------------------------------------------------------------

/** PowerShell のコメントの本文を行ごとに読む。文字列は1行の中で読み飛ばす。 */
export function powershellProse(lines: readonly string[]): Prose {
  const out: Prose = new Map();
  const state = { inBlock: false };
  for (let index = 0; index < lines.length; index += 1) {
    const text = powershellLine(lines[index] ?? "", state);
    if (text !== "") {
      out.set(index + 1, text);
    }
  }
  return out;
}

/** 1行のコメント本文。ブロックコメントの継続を更新する。 */
function powershellLine(line: string, state: { inBlock: boolean }): string {
  const chars = charsOf(line);
  const n = chars.length;
  let parts = "";
  let i = 0;
  while (i < n) {
    if (state.inBlock) {
      const position = findFrom(chars, i, ["#", ">"]);
      if (position === undefined) {
        parts += chars.slice(i).join("");
        return parts;
      }
      parts += chars.slice(i, position).join("");
      i = position + 2;
      state.inBlock = false;
    } else if (startsWith(chars, i, ["<", "#"])) {
      state.inBlock = true;
      i += 2;
    } else if (chars[i] === "#") {
      parts += chars.slice(i + 1).join("");
      return parts;
    } else if (chars[i] === "'") {
      // 単一引用符の文字列。`''` は引用符1つ。
      let j = i + 1;
      while (j < n) {
        if (chars[j] === "'") {
          if (j + 1 < n && chars[j + 1] === "'") {
            j += 2;
            continue;
          }
          j += 1;
          break;
        }
        j += 1;
      }
      i = j;
    } else if (chars[i] === '"') {
      // 展開する文字列。バッククォートが次の1字を逃がす。
      let j = i + 1;
      while (j < n) {
        if (chars[j] === "`") {
          j += 2;
        } else if (chars[j] === '"') {
          j += 1;
          break;
        } else {
          j += 1;
        }
      }
      i = j;
    } else {
      i += 1;
    }
  }
  return parts;
}

// --- TypeScript --------------------------------------------------------------

/** 文字（コードポイント）の添字の範囲。始まりを含み、終わりを含まない。 */
export interface TypeScriptRange {
  readonly start: number;
  readonly end: number;
}

/** TypeScript の読み。 */
export interface TypeScriptRead {
  /** コメントの範囲。`//` の印と、ブロックコメントの両端の印を含む。 */
  readonly comments: readonly TypeScriptRange[];
  /** テンプレートの本文（`${}` の外の文字列の部分）の範囲。 */
  readonly templates: readonly TypeScriptRange[];
  /** 閉じていないコメント・文字列・テンプレートの理由。読めたら空。 */
  readonly errors: readonly string[];
}

/** 読みの中のコメント。 */
interface ScannedComment extends TypeScriptRange {
  /** 閉じているか。閉じていないブロックコメントはファイルの終わりまで。 */
  readonly terminated: boolean;
}

/** テンプレートの入れ子の1段。 */
interface TemplateFrame {
  /** `${` の中の `}` の深さ。0なら本文。 */
  depth: number;
  /** 今の本文の始まり。 */
  start: number;
}

/** 読みの中身。 */
interface Scan {
  readonly comments: readonly ScannedComment[];
  readonly templates: readonly TypeScriptRange[];
  readonly errors: readonly string[];
}

/** TypeScript のコメントの本文を行ごとに読む。文字列・テンプレート・正規表現の中は読まない。 */
export function typescriptProse(lines: readonly string[]): Prose {
  const chars = charsOf(lines.join("\n"));
  const scan = scanTypeScript(chars);
  const lineOf = lineFinder(chars);
  const out: Prose = new Map();
  for (const comment of scan.comments) {
    const from = commentBodyStart(chars, comment);
    const to = commentBodyEnd(chars, comment);
    let line = lineOf(from);
    let start = from;
    for (let index = from; index <= to; index += 1) {
      if (index === to || chars[index] === "\n") {
        const piece = chars.slice(start, index).join("");
        if (piece !== "") {
          out.set(line, `${out.get(line) ?? ""}${piece}`);
        }
        line += 1;
        start = index + 1;
      }
    }
  }
  return out;
}

/** TypeScript のコメントとテンプレートの本文の範囲、読めなかった理由を返す。 */
export function typescriptRead(source: string): TypeScriptRead {
  const scan = scanTypeScript(charsOf(source));
  return { comments: scan.comments, templates: scan.templates, errors: scan.errors };
}

/** コメントとテンプレートの本文の範囲を読む。文字列と正規表現は読み飛ばす。 */
function scanTypeScript(chars: readonly string[]): Scan {
  const n = chars.length;
  const lineOf = lineFinder(chars);
  const comments: ScannedComment[] = [];
  const templates: TypeScriptRange[] = [];
  const errors: string[] = [];
  const frames: TemplateFrame[] = [];
  let previous: string | undefined = undefined;
  // `previous` の字の、すぐ前の字（空白を飛ばさない）。`x!` と `return !` を見分ける。
  let beforePrevious: string | undefined = undefined;
  /** `(` の並び。それぞれの `(` が `if`・`while`・`for` の見出しか。 */
  const headerParens: boolean[] = [];
  /** `if (…)` などの `)` の直後か。文の始まりなので、`/` は正規表現になりうる。 */
  let afterHeader = false;
  let blockStart: number | undefined = undefined;
  let i = 0;
  while (i < n) {
    const c = chars[i] ?? "";
    if (c === "\n") {
      previous = undefined;
      i += 1;
      continue;
    }
    if (blockStart !== undefined) {
      if (startsWith(chars, i, ["*", "/"])) {
        comments.push({ start: blockStart, end: i + 2, terminated: true });
        blockStart = undefined;
        i += 2;
      } else {
        i += 1;
      }
      continue;
    }
    const frame = frames.at(-1);
    if (frame !== undefined && frame.depth === 0) {
      // テンプレートの本文。文字列なので、`//` もコメントではない。
      if (c === "\\") {
        i += 2;
        continue;
      }
      if (c === "`") {
        templates.push({ start: frame.start, end: i });
        frames.pop();
        i += 1;
        continue;
      }
      if (c === "$" && chars[i + 1] === "{") {
        templates.push({ start: frame.start, end: i });
        frame.depth = 1;
        previous = undefined;
        beforePrevious = undefined;
        afterHeader = false;
        i += 2;
        continue;
      }
      i += 1;
      continue;
    }
    if (frame !== undefined) {
      // `${}` の中。`{}` の深さを数え、閉じればテンプレートの本文へ戻る。字句の読みは外と同じ。
      if (c === "{") {
        frame.depth += 1;
        i += 1;
        continue;
      }
      if (c === "}") {
        frame.depth -= 1;
        if (frame.depth === 0) {
          frame.start = i + 1;
        }
        i += 1;
        continue;
      }
    }
    if (c === "/" && chars[i + 1] === "/") {
      const start = i;
      i = endOfLine(chars, i);
      comments.push({ start, end: i, terminated: true });
      continue;
    }
    if (c === "/" && chars[i + 1] === "*") {
      blockStart = i;
      i += 2;
      continue;
    }
    if (
      c === "/" &&
      (regexCanStart(previous, beforePrevious, afterHeader) || keywordBeforeSlash(chars, i))
    ) {
      const end = regexEnd(chars, i);
      if (end === undefined) {
        // 除算を正規表現と読み違えた可能性がある。`/` を字句として読み進め、コメントを落とさない。
        i += 1;
      } else {
        i = end;
      }
      afterHeader = false;
      continue;
    }
    if (c === "'" || c === '"') {
      afterHeader = false;
      i = scanQuote(chars, i, c, errors, lineOf);
      continue;
    }
    if (c === "`") {
      afterHeader = false;
      frames.push({ depth: 0, start: i + 1 });
      i += 1;
      continue;
    }
    if (c !== " " && c !== "\t") {
      if (c === "(") {
        headerParens.push(isControlHeader(chars, i));
      } else if (c === ")") {
        afterHeader = headerParens.pop() ?? false;
      } else {
        afterHeader = false;
      }
      beforePrevious = chars[i - 1];
      previous = c;
    }
    i += 1;
  }
  if (blockStart !== undefined) {
    errors.push(`line ${String(lineOf(blockStart))}: Unterminated multiline comment`);
    comments.push({ start: blockStart, end: n, terminated: false });
  }
  for (const frame of frames) {
    errors.push(`line ${String(lineOf(Math.max(0, frame.start - 1)))}: Unterminated string`);
    templates.push({ start: frame.start, end: n });
  }
  return { comments, templates, errors };
}

/** 引用符の字句を読み、次の位置を返す。閉じなければ理由を足して行末を返す。 */
function scanQuote(
  chars: readonly string[],
  i: number,
  quote: string,
  errors: string[],
  lineOf: (index: number) => number,
): number {
  const end = typescriptQuotedEnd(chars, i, quote);
  if (end !== undefined) {
    return end;
  }
  errors.push(`line ${String(lineOf(i))}: Unterminated string`);
  return endOfLine(chars, i);
}

/** コメントの本文の始まり。`///` と `//!` は3字目も本文に入れない。 */
function commentBodyStart(chars: readonly string[], comment: ScannedComment): number {
  if (chars[comment.start] === "/" && chars[comment.start + 1] === "/") {
    const after = comment.start + 2;
    return chars[after] === "/" || chars[after] === "!" ? after + 1 : after;
  }
  return Math.min(comment.start + 2, comment.end);
}

/** コメントの本文の終わり（閉じる印は本文に入れない）。 */
function commentBodyEnd(chars: readonly string[], comment: ScannedComment): number {
  if (chars[comment.start] === "/" && chars[comment.start + 1] === "/") {
    return comment.end;
  }
  return comment.terminated ? comment.end - 2 : comment.end;
}

/** `from` から行末（`\n` の位置）。無ければファイルの終わり。 */
function endOfLine(chars: readonly string[], from: number): number {
  return findFrom(chars, from, ["\n"]) ?? chars.length;
}

/** `i` から始まる文字列の閉じた次の位置。行末までに閉じなければ `undefined`。 */
function typescriptQuotedEnd(
  chars: readonly string[],
  i: number,
  quote: string,
): number | undefined {
  let index = i + 1;
  while (index < chars.length) {
    const c = chars[index];
    if (c === "\\") {
      index += 2;
    } else if (c === quote) {
      return index + 1;
    } else if (c === "\n") {
      return undefined;
    } else {
      index += 1;
    }
  }
  return undefined;
}

/** `i` から始まる正規表現リテラルの閉じた次の位置。行末までに閉じなければ `undefined`。 */
function regexEnd(chars: readonly string[], i: number): number | undefined {
  let index = i + 1;
  let inClass = false;
  while (index < chars.length) {
    const c = chars[index];
    if (c === "\\" && chars[index + 1] !== "\n") {
      index += 2;
    } else if (c === "\n") {
      return undefined;
    } else if (c === "[") {
      inClass = true;
      index += 1;
    } else if (c === "]") {
      inClass = false;
      index += 1;
    } else if (c === "/" && !inClass) {
      index += 1;
      while (index < chars.length && isAsciiAlphaNumeric(chars[index] ?? "")) {
        index += 1;
      }
      return index;
    } else {
      index += 1;
    }
  }
  return undefined;
}

/**
 * `/` が正規表現の始まりになりうる、直前の字か。除算と紛れうる所は、この推し量りのまま。
 * `!` は非 null の印（`x!`）にも否定の演算子にもなるので、すぐ前の字で見分ける（非 null の印は式に続けて書く）。
 * `if (…)`・`while (…)`・`for (…)` の直後は文の始まりなので、`/` は正規表現。
 */
function regexCanStart(
  previous: string | undefined,
  before: string | undefined,
  afterHeader: boolean,
): boolean {
  if (afterHeader) {
    return true;
  }
  if (previous === undefined) {
    return true;
  }
  if (previous === "!") {
    return before === undefined || !/[\p{Alphabetic}\p{N}_$)\]]/u.test(before);
  }
  return "([{,;:=!?&|+-*%^~<>".includes(previous);
}

/** `(` の前に `if`・`while`・`for` の語があるか。 */
function isControlHeader(chars: readonly string[], index: number): boolean {
  return isKeywordBefore(chars, index, ["if", "while", "for"]);
}

/** `/` の前の語が、その後に式を取る語か（`return /re/` の `/` は正規表現）。 */
function keywordBeforeSlash(chars: readonly string[], index: number): boolean {
  return isKeywordBefore(chars, index, [
    "return",
    "case",
    "throw",
    "typeof",
    "instanceof",
    "in",
    "of",
    "delete",
    "void",
    "new",
    "yield",
    "await",
    "else",
    "do",
  ]);
}

/** `index` の直前（同じ行の空白を飛ばす）の語が `words` に含まれるか。 */
function isKeywordBefore(
  chars: readonly string[],
  index: number,
  words: readonly string[],
): boolean {
  let end = index;
  while (end > 0 && (chars[end - 1] === " " || chars[end - 1] === "\t")) {
    end -= 1;
  }
  let start = end;
  while (start > 0 && /[A-Za-z_$]/u.test(chars[start - 1] ?? "")) {
    start -= 1;
  }
  return words.includes(chars.slice(start, end).join(""));
}

function isAsciiAlphaNumeric(c: string): boolean {
  return (c >= "0" && c <= "9") || (c >= "A" && c <= "Z") || (c >= "a" && c <= "z") || c === "_";
}

// --- TOML --------------------------------------------------------------------

/** 行をまたぐ文字列の種類。toml の複数行の文字列だけが行をまたぐ。 */
type TomlQuote = "basic" | "literal";

interface TomlState {
  multiline: TomlQuote | undefined;
}

/** TOMLのコメントの本文を行ごとに読む。文字列の中の `#` は読まない。 */
export function tomlProse(lines: readonly string[]): Prose {
  const out: Prose = new Map();
  const state: TomlState = { multiline: undefined };
  for (let index = 0; index < lines.length; index += 1) {
    const text = tomlLine(lines[index] ?? "", state);
    if (text !== "") {
      out.set(index + 1, text);
    }
  }
  return out;
}

/** 複数行の文字列を閉じる印。 */
function tomlClosing(quote: TomlQuote): readonly string[] {
  return quote === "basic" ? ['"', '"', '"'] : ["'", "'", "'"];
}

/**
 * 1行のコメント本文。複数行の文字列の継続を更新する。
 *
 * 基本文字列（`"…"`・`"""…"""`）では `\` が次の文字をエスケープする。リテラル文字列（`'…'`・`'''…'''`）ではエスケープしない。
 * `#` は文字列の外ならどこでもコメントの始まり。
 */
function tomlLine(line: string, state: TomlState): string {
  const chars = charsOf(line);
  const n = chars.length;
  let i = 0;
  while (i < n) {
    if (state.multiline !== undefined) {
      const quote = state.multiline;
      const closing = tomlClosing(quote);
      if (quote === "basic" && chars[i] === "\\") {
        // 複数行の基本文字列では、`\` が次の文字をエスケープする（`"""` も中に書ける）。
        i += 2;
      } else if (startsWith(chars, i, closing)) {
        // 閉じる印の直前に置ける引用符は2つまで。印に続く分も同じ並びなのでまとめて読む。
        let end = i + 3;
        while (end < n && chars[end] === closing[0]) {
          end += 1;
        }
        state.multiline = undefined;
        i = end;
      } else {
        i += 1;
      }
      continue;
    }
    if (chars[i] === "#") {
      return chars.slice(i + 1).join("");
    }
    if (startsWith(chars, i, ['"', '"', '"'])) {
      state.multiline = "basic";
      i += 3;
    } else if (startsWith(chars, i, ["'", "'", "'"])) {
      state.multiline = "literal";
      i += 3;
    } else if (chars[i] === '"') {
      const end = quotedEnd(chars, i + 1, '"', "\\");
      if (end === undefined) {
        return "";
      }
      i = end;
    } else if (chars[i] === "'") {
      const position = findFrom(chars, i + 1, ["'"]);
      if (position === undefined) {
        return "";
      }
      i = position + 1;
    } else {
      i += 1;
    }
  }
  return "";
}

// --- YAML --------------------------------------------------------------------

/** YAMLのコメントの本文を行ごとに読む。 */
export function yamlProse(lines: readonly string[]): Prose {
  const out: Prose = new Map();
  for (let index = 0; index < lines.length; index += 1) {
    const text = yamlLine(lines[index] ?? "");
    if (text !== "") {
      out.set(index + 1, text);
    }
  }
  return out;
}

/** 1行のコメント本文。コメントが無ければ空。 */
function yamlLine(line: string): string {
  const start = yamlCommentStart(line);
  return start === undefined
    ? ""
    : charsOf(line)
        .slice(start + 1)
        .join("");
}

/**
 * コメントの `#` の位置（文字（コードポイント）の添字）。コメントが無ければ `undefined`。
 *
 * `#` が行頭か空白の直後のときだけコメントの始まり。引用はその行の中でだけ読み、二重引用符は `\` でエスケープし、単一引用符の中の `''` は引用符1つ。
 * 引用符が引用を始めるのは、スカラーの頭にあるときだけ。
 */
export function yamlCommentStart(line: string): number | undefined {
  const chars = charsOf(line);
  const n = chars.length;
  let i = 0;
  while (i < n) {
    const c = chars[i];
    if (c === '"' && quoteStartsScalar(chars, i)) {
      const end = quotedEnd(chars, i + 1, '"', "\\");
      if (end === undefined) {
        return undefined;
      }
      i = end;
    } else if (c === "'" && quoteStartsScalar(chars, i)) {
      let j = i + 1;
      while (j < n) {
        if (chars[j] === "'") {
          if (j + 1 < n && chars[j + 1] === "'") {
            j += 2;
            continue;
          }
          j += 1;
          break;
        }
        j += 1;
      }
      i = j;
    } else if (c === "#" && (i === 0 || isSpaceOrTab(chars[i - 1] ?? ""))) {
      return i;
    } else {
      i += 1;
    }
  }
  return undefined;
}

/**
 * `i` の引用符がスカラーを始めるか。
 *
 * yaml の引用符が引用を始めるのは、その引用符がスカラーの頭にあるときだけ。行頭、空白・タブの直後、`[`・`{`・`,` の直後を頭とする。
 */
function quoteStartsScalar(chars: readonly string[], i: number): boolean {
  if (i === 0) {
    return true;
  }
  const previous = chars[i - 1] ?? "";
  return (
    previous === " " ||
    previous === "\t" ||
    previous === "[" ||
    previous === "{" ||
    previous === ","
  );
}

// --- Markdown ----------------------------------------------------------------

/** Markdown の本文を行ごとに読む。フェンスのコードブロックの中は除く。 */
export function markdownProse(lines: readonly string[]): Prose {
  const out: Prose = new Map();
  let fence: { readonly character: string; readonly length: number } | undefined = undefined;
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index] ?? "";
    const stripped = trimStartWhitespace(line);
    const run = fenceRun(stripped);
    if (fence === undefined) {
      if (run === undefined) {
        out.set(index + 1, line);
      } else {
        fence = run;
      }
      continue;
    }
    if (run !== undefined) {
      if (
        run.character === fence.character &&
        run.length >= fence.length &&
        trimWhitespace(stripped.slice(run.length)) === ""
      ) {
        fence = undefined;
      }
    }
  }
  return out;
}

/** 行頭のフェンスの字と長さ（`` ``` `` か `~~~` の3つ以上）。 */
function fenceRun(
  text: string,
): { readonly character: string; readonly length: number } | undefined {
  const first = Array.from(text)[0];
  if (first === undefined || (first !== "`" && first !== "~")) {
    return undefined;
  }
  let length = 0;
  for (const c of text) {
    if (c !== first) {
      break;
    }
    length += 1;
  }
  return length >= 3 ? { character: first, length } : undefined;
}
