// パスからテストの対象を決める。
import { readFile, stat } from "node:fs/promises";
import { join } from "node:path";

import { listFiles } from "../../lib/git.ts";
import { describeError } from "../../lib/json.ts";
import { mapLimit } from "../../lib/parallel.ts";
import type { DataScan } from "./scan.ts";

/** テストの対象。 */
export interface Target {
  readonly name: string;
  readonly path: string;
  readonly scan: DataScan;
}

/** `tests/<name>.rs` か `tests/<name>/main.rs` の `<name>`。共通の補助なら `undefined`。 */
export function testTarget(
  packageName: string,
  rest: string,
  dirs: ReadonlySet<string>,
  flat: ReadonlySet<string>,
): string | undefined {
  if (rest.includes("/")) {
    const dir = rest.slice(0, rest.indexOf("/"));
    const key = `${packageName}/${dir}`;
    return dirs.has(key) || flat.has(key) ? dir : undefined;
  }
  return rest.endsWith(".rs") ? rest.slice(0, -3) : undefined;
}

/** テストの対象のディレクトリと、`tests/<name>.rs` の名前。 */
export function targets(paths: readonly string[]): {
  readonly dirs: ReadonlySet<string>;
  readonly flat: ReadonlySet<string>;
} {
  const dirs = new Set<string>();
  const flat = new Set<string>();
  for (const path of paths) {
    const relative = testsRelative(path);
    if (relative === undefined) {
      continue;
    }
    const [packageName, rest] = relative;
    const slash = rest.indexOf("/");
    if (slash >= 0) {
      const dir = rest.slice(0, slash);
      if (rest.slice(slash + 1) === "main.rs" && !dir.includes("/")) {
        dirs.add(`${packageName}/${dir}`);
      }
    } else if (rest.endsWith(".rs")) {
      let name = rest;
      while (name.endsWith(".rs")) {
        name = name.slice(0, -3);
      }
      flat.add(`${packageName}/${name}`);
    }
  }
  return { dirs, flat };
}

/** `crates/<package>/tests/<rest>`。 */
export function testsRelative(path: string): readonly [string, string] | undefined {
  return packageRelative(path, "tests/");
}

/** `crates/<package>/src/<rest>`、または同じパッケージの `tests/<rest>`。 */
export function packageSource(path: string): readonly [string, string] | undefined {
  return srcRelative(path) ?? testsRelative(path);
}

/** `crates/<package>/src/<rest>`。 */
export function srcRelative(path: string): readonly [string, string] | undefined {
  return packageRelative(path, "src/");
}

/** `crates/<package>/<subdirectory><rest>`。 */
function packageRelative(
  path: string,
  subdirectory: string,
): readonly [string, string] | undefined {
  const prefix = "crates/";
  if (!path.startsWith(prefix)) {
    return undefined;
  }
  const rest = path.slice(prefix.length);
  const slash = rest.indexOf("/");
  if (slash < 0) {
    return undefined;
  }
  const packageName = rest.slice(0, slash);
  const after = rest.slice(slash + 1);
  if (!after.startsWith(subdirectory)) {
    return undefined;
  }
  if (packageName.length === 0 || packageName.includes("/")) {
    return undefined;
  }
  return [packageName, after.slice(subdirectory.length)];
}

/** `crates/` の下の、追跡しているファイルと無視していない未追跡のファイルのうち、実在するもの。 */
export async function listedSources(root: string): Promise<readonly string[]> {
  const paths = await listFiles(root, "all", ["crates"]);
  const exists = await mapLimit(paths, 64, async (path) => {
    try {
      return (await stat(join(root, path))).isFile();
    } catch {
      // 消してまだステージしていないファイルは読めないので除く。
      return false;
    }
  });
  const found: string[] = [];
  for (let index = 0; index < paths.length; index += 1) {
    if (exists[index] === true) {
      found.push(paths[index] ?? "");
    }
  }
  return found;
}

/** ファイルをUTF-8の文字列として読む。不正なバイト列は置換する。 */
export async function read(root: string, path: string): Promise<string> {
  const full = join(root, path);
  try {
    const bytes = await readFile(full);
    return new TextDecoder("utf-8", { fatal: false, ignoreBOM: true }).decode(bytes);
  } catch (error) {
    throw new Error(`cannot read ${full}: ${describeError(error)}`, { cause: error });
  }
}
