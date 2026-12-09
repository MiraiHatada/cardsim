// 文字の並びと行の分け方。

/**
 * 改行で行に分ける。最後の改行の後の空行は作らず、`\r\n` の `\r` は落とす。
 *
 * 子のプロセスの出力と、取得したデータの本文の両方に使う。
 */
export function linesOf(text: string): readonly string[] {
  const lines = text.split("\n");
  if (lines.length > 0 && lines[lines.length - 1] === "") {
    lines.pop();
  }
  return lines.map((line) => (line.endsWith("\r") ? line.slice(0, -1) : line));
}
