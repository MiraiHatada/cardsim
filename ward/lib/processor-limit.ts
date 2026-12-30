// 起動時に `.devrepo` の `[processors]` が指定するファイルからアフィニティと優先度を読む。子プロセスは両方を継ぐ。
// モードごとの値は設定ファイルの書き手が決める。ここでは制限を強める場合だけ適用する。
// `.devrepo`・節・設定ファイルのどれかが無ければ何もしない。
// 設定が不正な場合や適用に失敗した場合は、制限なしで実行せずにエラーにする。
import { readFile } from "node:fs/promises";
import { constants as osConstants, getPriority, setPriority } from "node:os";
import { dirname, resolve } from "node:path";

import { readAffinity, writeAffinity } from "./affinity.ts";
import { DEVELOPMENT_MARK, type Entry, readDevRepo } from "./devrepo.ts";
import { isMissingFile } from "./fs.ts";
import { describeError, isRecord, parseJson } from "./json.ts";
import { runProcess } from "./process.ts";

/** `.devrepo` の節の名前。 */
const SECTION = "processors";
/** 設定ファイルを指定するキー。値は本体のチェックアウトのルートからの相対パス。 */
const FILE_KIND = "limit-file";

/** 手で急いで回すときに、制限を適用させない引数。 */
export const ALL_CORES = "--all-cores";

/** 一覧に出す、全部のコマンドに付けられる引数の説明。 */
export const ALL_CORES_USAGE: readonly string[] = [
  "options:",
  `  ${ALL_CORES}  ignore the processor limit of this checkout (the children that run ward or yard still follow it)`,
];

/** `ALL_CORES` を引数から取り除く。コマンドの前後どちらに書いてもよい。 */
export function takeAllCores(args: readonly string[]): {
  readonly args: readonly string[];
  readonly allCores: boolean;
} {
  const rest = args.filter((argument) => argument !== ALL_CORES);
  return { args: rest, allCores: rest.length !== args.length };
}

/** 設定ファイルの優先度名と `os.setPriority` の値（大きいほど優先度が低い）。 */
const PRIORITIES: ReadonlyMap<string, number> = new Map([
  ["idle", osConstants.priority.PRIORITY_LOW],
  ["below-normal", osConstants.priority.PRIORITY_BELOW_NORMAL],
  ["normal", osConstants.priority.PRIORITY_NORMAL],
]);

/** 当てる値。 */
export interface ProcessorLimit {
  /** 使ってよい論理プロセッサのマスク。 */
  readonly processors: bigint;
  /** `os.setPriority` の値。 */
  readonly priority: number;
}

/** 制限の適用に使う Git とOSの操作。 */
export interface LimitPorts {
  /** `root` と同じリポジトリにある本体のチェックアウトのルート。 */
  readonly mainRoot: (root: string) => Promise<string>;
  readonly affinity: () => bigint;
  readonly setAffinity: (mask: bigint) => void;
  readonly priority: () => number;
  readonly setPriority: (value: number) => void;
}

/** worktree から呼んでも本体のチェックアウトのルートを返す。 */
async function mainRootByGit(root: string): Promise<string> {
  const result = await runProcess(
    "git",
    ["-C", root, "rev-parse", "--path-format=absolute", "--git-common-dir"],
    root,
  );
  if (result.code !== 0) {
    throw new Error(`git rev-parse failed: ${result.stderr.toString("utf8").trim()}`);
  }
  return dirname(resolve(result.stdout.toString("utf8").trim()));
}

/** Git とOSを直接呼ぶ実装。 */
const REAL_PORTS: LimitPorts = {
  mainRoot: mainRootByGit,
  affinity: () => readAffinity().process,
  setAffinity: writeAffinity,
  priority: () => getPriority(),
  setPriority: (value) => {
    setPriority(value);
  },
};

/** 設定ファイルの内容を解析する。エラーには `path` を添える。 */
export function parseProcessorLimit(text: string, path: string): ProcessorLimit {
  const rewrite = "write it again with `pnpm zaako loop limit <mode>`";
  let value: unknown;
  try {
    value = parseJson(text, path);
  } catch (error) {
    throw new Error(`${describeError(error)}; ${rewrite}`, { cause: error });
  }
  if (!isRecord(value)) {
    throw new Error(`${path}: the limit is not an object; ${rewrite}`);
  }
  const { mode, processors, priority } = value;
  if (typeof mode !== "string") {
    throw new Error(`${path}: the limit has no "mode"; ${rewrite}`);
  }
  if (typeof processors !== "string" || !/^0x[0-9a-f]+$/iu.test(processors)) {
    throw new Error(`${path}: the limit has no hexadecimal "processors"; ${rewrite}`);
  }
  const mask = BigInt(processors);
  if (mask === 0n) {
    throw new Error(`${path}: "processors" names no processor; ${rewrite}`);
  }
  const level = typeof priority === "string" ? PRIORITIES.get(priority) : undefined;
  if (level === undefined) {
    throw new Error(`${path}: the limit has no known "priority"; ${rewrite}`);
  }
  return { processors: mask, priority: level };
}

/** `[processors]` 節から設定ファイルのパスを取り出す。指定は1行に限る。 */
function limitFileOf(entries: readonly Entry[]): string {
  const [entry, ...rest] = entries;
  if (entry === undefined || rest.length > 0 || entry.kind !== FILE_KIND || entry.value === "") {
    throw new Error(
      `${DEVELOPMENT_MARK}: the section [${SECTION}] takes one line: ${FILE_KIND}<TAB>path`,
    );
  }
  return entry.value;
}

/** アフィニティは広げず、優先度は上げない。使える論理プロセッサに重なりが無ければアフィニティは変えない。 */
function narrow(limit: ProcessorLimit, ports: LimitPorts): void {
  const current = ports.affinity();
  const shared = current & limit.processors;
  if (shared !== 0n && shared !== current) {
    ports.setAffinity(shared);
  }
  if (ports.priority() < limit.priority) {
    ports.setPriority(limit.priority);
  }
}

/** `root` のチェックアウトで指定したCPU制限をこのプロセスに適用する。 */
export async function applyProcessorLimit(
  root: string,
  ports: LimitPorts = REAL_PORTS,
): Promise<void> {
  const entries = (await readDevRepo(root)).sections?.get(SECTION);
  if (entries === undefined) {
    return;
  }
  const file = limitFileOf(entries);
  let path: string;
  try {
    path = resolve(await ports.mainRoot(root), file);
  } catch (error) {
    throw new Error(`${file}: cannot find the main checkout: ${describeError(error)}`, {
      cause: error,
    });
  }
  let text: string;
  try {
    text = await readFile(path, "utf8");
  } catch (error) {
    if (isMissingFile(error)) {
      return;
    }
    throw new Error(`cannot read ${path}: ${describeError(error)}`, { cause: error });
  }
  const limit = parseProcessorLimit(text, path);
  try {
    narrow(limit, ports);
  } catch (error) {
    throw new Error(`${path}: cannot apply the limit: ${describeError(error)}`, { cause: error });
  }
}
