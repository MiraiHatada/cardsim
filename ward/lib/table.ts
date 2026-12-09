// 端末に出す表組み。見出し・`-` の区切り・各行を、表示の幅（`width.ts`）でそろえる。
import { displayWidth } from "./width.ts";

/** 表の列の寄せ方。 */
export interface TableColumn {
  /** 右寄せにするか。 */
  readonly right?: boolean;
}

/**
 * 表の行の並び（見出し・`-` の区切り・各行）。
 *
 * 最後の列は幅を詰めない（末尾の空白も残さない）。列の数より `columns` が短いときは、残りを左寄せにする。
 */
export function tableLines(
  headers: readonly string[],
  rows: readonly (readonly string[])[],
  columns: readonly TableColumn[] = [],
): readonly string[] {
  const widths: number[] = headers.map((header) => displayWidth(header));
  for (const row of rows) {
    for (let index = 0; index < widths.length; index += 1) {
      widths[index] = Math.max(widths[index] ?? 0, displayWidth(row[index] ?? ""));
    }
  }
  const lines: string[] = [formatRow(headers, widths, columns)];
  lines.push(widths.map((width) => "-".repeat(width)).join("  "));
  for (const row of rows) {
    lines.push(formatRow(row, widths, columns));
  }
  return lines;
}

/** 1行を列の幅に合わせて並べる。最後の列は詰めない。 */
function formatRow(
  cells: readonly string[],
  widths: readonly number[],
  columns: readonly TableColumn[],
): string {
  const parts: string[] = [];
  for (let index = 0; index < cells.length; index += 1) {
    const cell = cells[index] ?? "";
    const width = widths[index] ?? 0;
    if (index === cells.length - 1) {
      parts.push(cell);
    } else if (columns[index]?.right === true) {
      parts.push(padStart(cell, width));
    } else {
      parts.push(padEnd(cell, width));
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
