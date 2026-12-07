// 検査の結果の表と、秒の表し方。
//
// 列は Item / What / Result / Seconds / Skip reason の5つ。幅は端末での表示の幅で決め、全角の文字を2として数える。最後の列は詰めない。
// Seconds は右寄せにする。
/** 表の行。 */
export interface Row {
  readonly name: string;
  readonly what: string;
  readonly result: string;
  readonly seconds: number;
  readonly reason: string;
}

/** 表の見出し。 */
const HEADERS: readonly string[] = ["Item", "What", "Result", "Seconds", "Skip reason"];

/** 秒を小数1桁にし、整数部分を3桁ごとに区切る。端数は偶数丸め。 */
const SECONDS = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
  useGrouping: true,
  roundingMode: "halfEven",
});

/** 秒を小数1桁にする（3桁の区切り無し。時間の長いテストプログラムの一覧に使う）。 */
const PLAIN_SECONDS = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
  useGrouping: false,
  roundingMode: "halfEven",
});

/** 秒を小数1桁で表し、整数部分を3桁ごとに区切る。 */
export function formatSeconds(seconds: number): string {
  return SECONDS.format(seconds);
}

/** 秒を小数1桁で表す（区切り無し）。 */
export function formatSecondsPlain(seconds: number): string {
  return PLAIN_SECONDS.format(seconds);
}

/** 端末での文字列の幅。CJKの文字は2セル、その他は1セル。 */
export function displayWidth(text: string): number {
  let width = 0;
  for (const character of text) {
    width += isWide(character.codePointAt(0) ?? 0) ? 2 : 1;
  }
  return width;
}

/** 幅の広い文字か。 */
function isWide(code: number): boolean {
  return (
    (code >= 0x1100 && code <= 0x115f) ||
    (code >= 0x2e80 && code <= 0xa4cf) ||
    (code >= 0xac00 && code <= 0xd7a3) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xfe30 && code <= 0xfe4f) ||
    (code >= 0xff00 && code <= 0xff60) ||
    (code >= 0xffe0 && code <= 0xffe6)
  );
}

/** 表の行の並び（見出し・区切り・各行）。 */
export function tableLines(rows: readonly Row[]): readonly string[] {
  const cells: string[][] = rows.map((row) => [
    row.name,
    row.what,
    row.result,
    formatSeconds(row.seconds),
    row.reason,
  ]);
  const widths: number[] = HEADERS.map((header) => displayWidth(header));
  for (const row of cells) {
    for (let index = 0; index < widths.length; index += 1) {
      widths[index] = Math.max(widths[index] ?? 0, displayWidth(row[index] ?? ""));
    }
  }
  const lines: string[] = [formatRow(HEADERS, widths)];
  lines.push(widths.map((width) => "-".repeat(width)).join("  "));
  for (const row of cells) {
    lines.push(formatRow(row, widths));
  }
  return lines;
}

/** 1行を列の幅に合わせて並べる。最後の列は詰めない。 */
function formatRow(cells: readonly string[], widths: readonly number[]): string {
  const parts: string[] = [];
  for (let index = 0; index < cells.length; index += 1) {
    const cell = cells[index] ?? "";
    if (index === cells.length - 1) {
      parts.push(cell);
    } else if (index === 3) {
      parts.push(padStart(cell, widths[index] ?? 0));
    } else {
      parts.push(padEnd(cell, widths[index] ?? 0));
    }
  }
  return parts.join("  ").trimEnd();
}

/** 幅まで後ろに空白を足す。 */
function padEnd(text: string, width: number): string {
  return text + " ".repeat(Math.max(0, width - displayWidth(text)));
}

/** 幅まで前に空白を足す。 */
function padStart(text: string, width: number): string {
  return " ".repeat(Math.max(0, width - displayWidth(text))) + text;
}
