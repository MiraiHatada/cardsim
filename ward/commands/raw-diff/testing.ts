// テストで共有する小さな補助。
import { mkdir, mkdtemp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { isRecord } from "../../lib/json.ts";
import { rawDir } from "./versions.ts";

/** テストのJSONを読む。 */
export function json(text: string): unknown {
  const value: unknown = JSON.parse(text);
  return value;
}

/** オブジェクトとして読む。 */
export function record(value: unknown): Record<string, unknown> {
  if (!isRecord(value)) {
    throw new Error("not an object");
  }
  return value;
}

/** 差分の部分の名前。 */
export function partNames(parts: readonly (readonly [string, unknown])[]): readonly string[] {
  return parts.map(([name]) => name);
}

/** 一時ディレクトリを作り、`data/fetched` を用意する。 */
export async function testRoot(): Promise<string> {
  const root = await mkdtemp(join(tmpdir(), "raw-diff-"));
  await mkdir(rawDir(root).full, { recursive: true });
  return root;
}
