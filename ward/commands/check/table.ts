// 検査の結果の表と、秒の表し方。
//
// 列は Item / What / Result / Seconds / Skip reason の5つ。Seconds は右寄せにする。
import { type TableColumn, tableLines as formatTable } from "../../lib/table.ts";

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

/** 列の寄せ方。Seconds（4列目）だけ右寄せにする。 */
const COLUMNS: readonly TableColumn[] = HEADERS.map((_, index) => ({ right: index === 3 }));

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

/** 表の行の並び（見出し・区切り・各行）。 */
export function tableLines(rows: readonly Row[]): readonly string[] {
  const cells = rows.map((row) => [
    row.name,
    row.what,
    row.result,
    formatSeconds(row.seconds),
    row.reason,
  ]);
  return formatTable(HEADERS, cells, COLUMNS);
}
