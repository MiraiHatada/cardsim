// 検査するファイルと、その中身を集める。
import { listFiles } from "../../lib/git.ts";

import { diffBase, newFiles, parseChangedLines, type ChangedFile } from "./diff.ts";
import { gitText } from "./git.ts";
import { inScope } from "./path.ts";
import { lineNumbers, readAtHead, readWorktree } from "./read.ts";

/** 範囲に入るファイルと、その中身（`head` の側。`head` が無ければ作業ツリー）。 */
export interface Source {
  readonly file: ChangedFile;
  readonly content: string;
}

/** 範囲に入るファイルを集め、中身を読む。 */
export async function collectSources(
  root: string,
  base: string,
  head: string | undefined,
): Promise<Source[]> {
  const point = await diffBase(root, base, head);
  const args = ["diff", "--unified=0", "--find-renames", "--no-color", point];
  if (head !== undefined) {
    args.push(head);
  }
  const changed = parseChangedLines(await gitText(root, args)).filter((file) => inScope(file.path));
  const sources: Source[] = [];
  if (head !== undefined) {
    const contents = await readAtHead(
      root,
      head,
      changed.map((file) => file.path),
    );
    for (const file of changed) {
      const content = contents.get(file.path);
      if (content !== undefined) {
        sources.push({ file, content });
      }
    }
  } else {
    for (const file of changed) {
      const content = await readWorktree(root, file.path);
      if (content !== undefined) {
        sources.push({ file, content });
      }
    }
  }
  // 追跡していない新しいファイルは差分に出ないので、全部の行が足された行として見る。
  const untracked = head === undefined ? await listFiles(root, "untracked") : [];
  for (const path of newFiles(changed, untracked, head)) {
    const content = await readWorktree(root, path);
    if (content === undefined) {
      continue;
    }
    sources.push({ file: { path, lines: lineNumbers(content) }, content });
  }
  return sources;
}

/** 追跡するファイルの全部を、すべての行を足された行として読む。 */
export async function collectAllSources(root: string): Promise<Source[]> {
  const tracked = (await listFiles(root, "tracked")).filter((path) => inScope(path));
  const sources: Source[] = [];
  for (const path of tracked) {
    const content = await readWorktree(root, path);
    if (content === undefined) {
      continue;
    }
    sources.push({ file: { path, lines: lineNumbers(content) }, content });
  }
  return sources;
}
