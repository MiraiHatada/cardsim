// 字の分類。`ja-style` の判定と差分の読みが共有する。
/** ASCIIの数字か。 */
export function isAsciiDigit(c: string): boolean {
  return c >= "0" && c <= "9";
}
