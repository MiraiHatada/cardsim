// Rust の字句。コメント・文字列・その他の字句を、位置と行つきで返す。
//
// `refs` と `data-tests` がコメント・文字列・印の範囲を特定するために使う。
// 位置は文字（コードポイント）の添え字。1行単位の正規表現では、複数行の文字列やコメントの中の `{` を区別できない。
/** 字句の種類。 */
export type Kind = "comment" | "string" | "code";

/** 字句1つ。文字列は引用符を含む。 */
export interface Lexeme {
  readonly kind: Kind;
  readonly text: string;
  /** 始まりの行（1から）。 */
  readonly line: number;
  readonly start: number;
  readonly end: number;
}

/** Rust の `char::is_alphanumeric` と同じ文字（Alphabetic か Numeric）。 */
const ALPHANUMERIC = /^[\p{Alphabetic}\p{N}]$/u;
/** Rust の `char::is_numeric` と同じ文字（Numeric）。 */
const NUMERIC = /^\p{N}$/u;

/** 字句に分ける。閉じない文字列・コメントはエラー。 */
export function lex(source: string): readonly Lexeme[] {
  const chars = Array.from(source);
  const n = chars.length;
  const newlines: number[] = [];
  const direct = source.length === n;
  const offsets = direct ? undefined : new Uint32Array(n + 1);
  if (offsets !== undefined) {
    let unit = 0;
    for (let index = 0; index < n; index += 1) {
      offsets[index] = unit;
      const char = chars[index] ?? "";
      if (char === "\n") {
        newlines.push(index);
      }
      unit += char.length;
    }
    offsets[n] = unit;
  } else {
    for (let index = 0; index < n; index += 1) {
      if (chars[index] === "\n") {
        newlines.push(index);
      }
    }
  }
  let lineCursor = 0;
  const lineOf = (index: number): number => {
    while (lineCursor < newlines.length && (newlines[lineCursor] ?? 0) < index) {
      lineCursor += 1;
    }
    return lineCursor + 1;
  };
  const out: Lexeme[] = [];
  let i = 0;
  while (i < n) {
    const c = chars[i] ?? "";
    const start = i;
    if (isWhitespace(c)) {
      i += 1;
      continue;
    }
    if (c === "/" && chars[i + 1] === "/") {
      i = findFrom(chars, i, "\n") ?? n;
      out.push(lexeme("comment", source, offsets, start, i, lineOf(start)));
      continue;
    }
    if (c === "/" && chars[i + 1] === "*") {
      let depth = 1;
      i += 2;
      while (depth > 0) {
        if (i >= n) {
          throw new Error("unterminated block comment");
        }
        if (chars[i] === "/" && chars[i + 1] === "*") {
          depth += 1;
          i += 2;
        } else if (chars[i] === "*" && chars[i + 1] === "/") {
          depth -= 1;
          i += 2;
        } else {
          i += 1;
        }
      }
      out.push(lexeme("comment", source, offsets, start, i, lineOf(start)));
      continue;
    }
    const rawEnd = rawStringEnd(chars, i);
    if (rawEnd !== undefined) {
      out.push(lexeme("string", source, offsets, start, rawEnd, lineOf(start)));
      i = rawEnd;
      continue;
    }
    if (c === '"' || ((c === "b" || c === "c") && chars[i + 1] === '"')) {
      let j = i + (c === '"' ? 1 : 2);
      for (;;) {
        if (j >= n) {
          throw new Error("unterminated string");
        }
        if (chars[j] === "\\") {
          j += 2;
        } else if (chars[j] === '"') {
          break;
        } else {
          j += 1;
        }
      }
      out.push(lexeme("string", source, offsets, start, j + 1, lineOf(start)));
      i = j + 1;
      continue;
    }
    let end = i + 1;
    if (c === "'" || (c === "b" && chars[i + 1] === "'")) {
      const j = i + (c === "'" ? 1 : 2);
      if (j < n && chars[j] === "\\") {
        const stop = findFrom(chars, j + 2, "'") ?? n;
        end = Math.min(stop + 1, n);
      } else if (j + 1 < n && chars[j + 1] === "'") {
        end = j + 2;
      } else {
        // ライフタイムかラベル。`'` を1字句として残し、続く名前は次の字句。
        end = j;
      }
    } else if (isAlphanumeric(c) || c === "_") {
      let j = i + 1;
      while (j < n && (isAlphanumeric(chars[j] ?? "") || chars[j] === "_")) {
        j += 1;
      }
      // 数の小数点（`1.5`）は続けるが、範囲（`0..5`）とメソッド（`1.max`）は切る。
      if (isNumeric(c)) {
        while (j + 1 < n && chars[j] === "." && isNumeric(chars[j + 1] ?? "")) {
          j += 2;
          while (j < n && (isAlphanumeric(chars[j] ?? "") || chars[j] === "_")) {
            j += 1;
          }
        }
      }
      end = j;
    }
    out.push(lexeme("code", source, offsets, start, end, lineOf(start)));
    i = end;
  }
  return out;
}

/** 空白にする範囲（文字の添え字、終わりを含まない）。 */
export interface Range {
  readonly start: number;
  readonly end: number;
}

/** `#[cfg(test)]` の付いた項目（`mod tests { … }` など）の範囲。字句は共有できる。 */
export function testItemRanges(source: string, lexemes: readonly Lexeme[]): readonly Range[] {
  const chars = Array.from(source);
  const tokens = lexemes.filter(
    (token) =>
      token.kind === "code" && (token.text === "{" || token.text === "}" || token.text === ";"),
  );
  const starts = lineStarts(chars);
  const ranges: Range[] = [];
  let line = 0;
  while (line < starts.length) {
    const start = starts[line] ?? 0;
    const end = starts[line + 1] ?? chars.length;
    const text = chars.slice(start, end).join("");
    const trimmed = text.trimStart();
    if (!trimmed.startsWith("#[cfg(test)]")) {
      line += 1;
      continue;
    }
    const attribute = start + (Array.from(text).length - Array.from(trimmed).length);
    // 複数行の文字列やコメントの中の `#[cfg(test)]` は属性ではない。
    if (
      lexemes.some(
        (token) => token.kind !== "code" && token.start < attribute && attribute < token.end,
      )
    ) {
      line += 1;
      continue;
    }
    const opener = tokens.find(
      (token) => token.start >= attribute && (token.text === "{" || token.text === ";"),
    );
    if (opener === undefined) {
      ranges.push({ start, end: chars.length });
      break;
    }
    if (opener.text === "{") {
      let depth = 0;
      let close: number | undefined;
      for (const token of tokens) {
        if (token.start < opener.start) {
          continue;
        }
        if (token.text === "{") {
          depth += 1;
        } else if (token.text === "}") {
          depth -= 1;
          if (depth === 0) {
            close = token.end;
            break;
          }
        }
      }
      if (close === undefined) {
        ranges.push({ start, end: chars.length });
        break;
      }
      ranges.push({ start, end: close });
      line = partitionPoint(starts, (lineStart) => lineStart <= close);
    } else {
      ranges.push({ start, end: opener.end });
      line = partitionPoint(starts, (lineStart) => lineStart <= opener.end);
    }
  }
  return ranges;
}

/** `ranges` の文字を空白にしたソース。改行は残す。 */
export function blankRanges(source: string, ranges: readonly Range[]): string {
  const out = Array.from(source);
  for (const range of ranges) {
    blankRange(out, range.start, range.end);
  }
  return out.join("");
}

/** 行の始まりの位置（文字の添え字）。 */
export function lineStarts(chars: readonly string[]): readonly number[] {
  const starts = [0];
  for (let index = 0; index < chars.length; index += 1) {
    if (chars[index] === "\n") {
      starts.push(index + 1);
    }
  }
  return starts;
}

/** 文字の添字から行の番号（1から）を返す関数。 */
export function lineFinder(chars: readonly string[]): (index: number) => number {
  const starts = lineStarts(chars);
  return (index: number): number => partitionPoint(starts, (start) => start <= index);
}

/** `predicate` が成り立つ先頭の並びの長さ（二分探索）。 */
export function partitionPoint(
  values: readonly number[],
  predicate: (value: number) => boolean,
): number {
  let low = 0;
  let high = values.length;
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    if (predicate(values[middle] ?? 0)) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return low;
}

function lexeme(
  kind: Kind,
  source: string,
  offsets: Uint32Array | undefined,
  start: number,
  end: number,
  line: number,
): Lexeme {
  const text =
    offsets === undefined
      ? source.slice(start, end)
      : source.slice(offsets[start] ?? 0, offsets[end] ?? 0);
  return { kind, text, line, start, end };
}

function blankRange(chars: string[], start: number, end: number): void {
  for (let index = start; index < end; index += 1) {
    if (chars[index] !== "\n") {
      chars[index] = " ";
    }
  }
}

/** `i` から始まる生文字列の終わりの次の位置。生文字列でなければ `undefined`。 */
function rawStringEnd(chars: readonly string[], i: number): number | undefined {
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
  const terminator = ['"', ...Array.from({ length: hashes }, () => "#")];
  const position = findPattern(chars, k + 1, terminator);
  if (position === undefined) {
    throw new Error("unterminated raw string");
  }
  return position + terminator.length;
}

function findFrom(chars: readonly string[], from: number, needle: string): number | undefined {
  for (let index = from; index < chars.length; index += 1) {
    if (chars[index] === needle) {
      return index;
    }
  }
  return undefined;
}

function findPattern(
  chars: readonly string[],
  from: number,
  pattern: readonly string[],
): number | undefined {
  if (chars.length < pattern.length) {
    return undefined;
  }
  for (let index = from; index <= chars.length - pattern.length; index += 1) {
    if (pattern.every((char, offset) => chars[index + offset] === char)) {
      return index;
    }
  }
  return undefined;
}

function isWhitespace(char: string): boolean {
  const code = char.charCodeAt(0);
  if (code < 0x80) {
    return code === 0x20 || (code >= 0x09 && code <= 0x0d);
  }
  return /^\s$/u.test(char);
}

function isAlphanumeric(char: string): boolean {
  const code = char.codePointAt(0) ?? 0;
  if (code < 0x80) {
    return (
      (code >= 0x30 && code <= 0x39) ||
      (code >= 0x41 && code <= 0x5a) ||
      (code >= 0x61 && code <= 0x7a)
    );
  }
  return ALPHANUMERIC.test(char);
}

function isNumeric(char: string): boolean {
  const code = char.codePointAt(0) ?? 0;
  if (code < 0x80) {
    return code >= 0x30 && code <= 0x39;
  }
  return NUMERIC.test(char);
}
