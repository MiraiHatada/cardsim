// JSONの読み。`JSON.parse` だけが型の外に出る境界なので、ここに閉じる。
/** JSONの値を `unknown` として読む。読めなければ、どのファイルかを添えたエラーにする。 */
export function parseJson(text: string, where: string): unknown {
  try {
    const value: unknown = JSON.parse(text);
    return value;
  } catch (error) {
    throw new Error(`${where}: invalid JSON: ${describeError(error)}`, { cause: error });
  }
}

/** `unknown` のエラーを1行で表す。 */
export function describeError(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

/** オブジェクトか（配列と `null` を除く）。 */
export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
