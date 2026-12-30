// 同時に処理する要素数に上限を設ける。

/** `items` を `limit` 個ずつ `fn` に通す。結果は `items` と同じ順。 */
export async function mapLimit<T, R>(
  items: readonly T[],
  limit: number,
  fn: (item: T, index: number) => Promise<R>,
): Promise<R[]> {
  const out: R[] = [];
  for (let start = 0; start < items.length; start += limit) {
    const chunk = items.slice(start, start + limit);
    const values = await Promise.all(
      chunk.map(async (item, offset) => await fn(item, start + offset)),
    );
    out.push(...values);
  }
  return out;
}
