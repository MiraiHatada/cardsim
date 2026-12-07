// 文字列の順。Rust の `String` の順（UTF-8のバイトの順）はコードポイントの順と同じ。
/** コードポイントの順に比べる。 */
export function compareCodePoints(a: string, b: string): number {
  const left = Array.from(a);
  const right = Array.from(b);
  const length = Math.min(left.length, right.length);
  for (let index = 0; index < length; index += 1) {
    const x = left[index] ?? "";
    const y = right[index] ?? "";
    if (x === y) {
      continue;
    }
    return (x.codePointAt(0) ?? 0) - (y.codePointAt(0) ?? 0);
  }
  return left.length - right.length;
}
