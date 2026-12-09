// 取得したHTMLのタグ・実体参照・空白を、差分を比べられるプレーンテキストに直す。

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
export const SECTION_BREAKS = /<hr>|\n/gu;
export const LEADING_KEYWORD = /^【([^】]+)】/u;

/** 文字が White_Space か。 */
function isWhitespace(char: string): boolean {
  return WHITESPACE_CHAR.test(char);
}

/** 両端の White_Space を落とす。 */
export function trimWhitespace(text: string): string {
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
export function trimStartWhitespace(text: string): string {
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
