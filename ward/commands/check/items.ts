// 検査の項目の並び。順番は表の順。組み込みの項目はどのチェックアウトでも同じで、開発のリポジトリでは `.devrepo` の `[items]` の項目を後ろに足す。
//
// `what` は表の What の欄に出す文。`-j` はどの回でも渡すので欄には書かない。
import { DEVELOPMENT_MARK, type Entry, readDevRepo } from "../../lib/devrepo.ts";
import type { Scope } from "./runner.ts";

/** `check` と `fullcheck` の違い。 */
export type CheckKind = "check" | "fullcheck";

/** `--build-only` での項目の扱い。何をどの設定でビルドするかは、項目の並びだけが決める。 */
export type Build =
  /** ビルドしない項目。飛ばす。 */
  | "skip"
  /** 項目そのものがビルド（clippy）か、ビルドだけをする形がある（`test` はテストを起こさずに止める）。 */
  | "same"
  /** 同じコマンドに `--no-run` を足す。 */
  | "no-run";

/** `ward-` の項目の中身。 */
export type WardTask =
  /** `pnpm --silent <args>`。開発の依存の道具は `pnpm --silent exec` で起こす。 */
  | { readonly kind: "pnpm"; readonly args: readonly string[] }
  /** `node --test ward`。 */
  | { readonly kind: "node-test" }
  /** `ward` の `npm-deps` コマンドを `ward/main.ts` の子のプロセスで回す（`node_modules` が要る）。 */
  | { readonly kind: "npm-deps" };

/** 1項目が回すもの。 */
export type Task =
  | { readonly kind: "command"; readonly command: readonly string[] }
  /** `ward`（TypeScript）のコマンドを `ward/main.ts` の子のプロセスで回す。 */
  | { readonly kind: "ward-command"; readonly args: readonly string[] }
  /** `ward`（TypeScript）の検査。`node_modules` が無ければ案内を出して落ちる。 */
  | { readonly kind: "ward"; readonly task: WardTask }
  /** テストプログラムを同時に流す。 */
  | { readonly kind: "tests"; scope: Scope };

/** 1項目。 */
export interface Item {
  readonly name: string;
  what: string;
  task: Task;
  skipReason: string;
  readonly build: Build;
}

/** コマンドの項目。 */
function command(parts: readonly string[]): Task {
  return { kind: "command", command: parts };
}

/** `ward` のコマンドの項目。 */
function wardCommand(parts: readonly string[]): Task {
  return { kind: "ward-command", args: parts };
}

/** 走らせる項目。`jaBase` は `ja-style` が見る差分の基点。 */
export function checkItems(jaBase: string): Item[] {
  return [
    {
      name: "fmt",
      what: "cargo fmt --all --check",
      task: command(["cargo", "fmt", "--all", "--check"]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "refs",
      what: "pnpm ward refs",
      task: wardCommand(["refs"]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "eol",
      what: "pnpm ward eol",
      task: wardCommand(["eol"]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "ja-style",
      what: `pnpm ward ja-style ${jaBase}`,
      task: wardCommand(["ja-style", jaBase]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "deps",
      what: "pnpm ward crate-deps",
      task: wardCommand(["crate-deps"]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "crate-graph",
      what: "pnpm ward crate-graph --check",
      task: wardCommand(["crate-graph", "--check"]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "gui-layers",
      what: "pnpm ward gui-layers",
      task: wardCommand(["gui-layers"]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "data-tests",
      what: "pnpm ward data-tests",
      task: wardCommand(["data-tests"]),
      skipReason: "",
      build: "skip",
    },
    {
      name: "ward-types",
      what: "pnpm exec tsc --noEmit -p ward",
      task: {
        kind: "ward",
        task: { kind: "pnpm", args: ["exec", "tsc", "--noEmit", "-p", "ward"] },
      },
      skipReason: "",
      build: "skip",
    },
    {
      name: "ward-lint",
      what: "pnpm exec oxlint -c ward/.oxlintrc.json --deny-warnings ward",
      task: {
        kind: "ward",
        task: {
          kind: "pnpm",
          args: ["exec", "oxlint", "-c", "ward/.oxlintrc.json", "--deny-warnings", "ward"],
        },
      },
      skipReason: "",
      build: "skip",
    },
    {
      name: "ward-fmt",
      what: "pnpm exec biome check ward package.json",
      task: {
        kind: "ward",
        task: { kind: "pnpm", args: ["exec", "biome", "check", "ward", "package.json"] },
      },
      skipReason: "",
      build: "skip",
    },
    {
      name: "ward-test",
      what: "node --test ward",
      task: { kind: "ward", task: { kind: "node-test" } },
      skipReason: "",
      build: "skip",
    },
    {
      name: "ward-deps",
      what: "pnpm ward npm-deps",
      task: { kind: "ward", task: { kind: "npm-deps" } },
      skipReason: "",
      build: "skip",
    },
    {
      name: "clippy",
      what: "cargo clippy --workspace --all-targets -- -D warnings",
      task: command(["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"]),
      skipReason: "",
      build: "same",
    },
    {
      name: "clippy-gui",
      what: "cargo clippy --workspace --all-targets --features cardsim-gui/control -- -D warnings",
      task: command([
        "cargo",
        "clippy",
        "--workspace",
        "--all-targets",
        "--features",
        "cardsim-gui/control",
        "--",
        "-D",
        "warnings",
      ]),
      skipReason: "",
      build: "same",
    },
    {
      name: "gui-window",
      what: "cargo test --workspace --features cardsim-gui/control --test window",
      task: command([
        "cargo",
        "test",
        "--workspace",
        "--features",
        "cardsim-gui/control",
        "--test",
        "window",
      ]),
      skipReason: "",
      build: "no-run",
    },
    {
      name: "test",
      what: "the test programs of the workspace, on the processors allowed to this process",
      task: { kind: "tests", scope: { kind: "workspace" } },
      skipReason: "",
      build: "same",
    },
  ];
}

/** `.devrepo` の `[items]` の1行。開発のリポジトリにだけある検査の項目。 */
export interface DevItem {
  /** 項目の名前。表の Item の欄と、`--only`・`--skip`・`[check]` の `items` が使う。 */
  readonly name: string;
  /** 走らせるコマンドと引数。 */
  readonly command: readonly string[];
}

/** 項目の名前の形。 */
const DEV_ITEM_NAME = /^[a-z0-9-]+$/u;

/**
 * `.devrepo` の `[items]` の行を読む。コマンドは空白で区切って引数にする（引用符は扱わない）。
 * 形に合わない名前・組み込みの項目と同じ名前・同じ節の中の重複・空のコマンドは、行の番号を添えたエラーにする。
 */
export function parseDevItems(
  entries: readonly Entry[],
  builtin: readonly string[],
): readonly DevItem[] {
  const items: DevItem[] = [];
  const seen = new Set<string>();
  for (const entry of entries) {
    const where = `${DEVELOPMENT_MARK}:${entry.line}`;
    if (!DEV_ITEM_NAME.test(entry.kind)) {
      throw new Error(
        `${where}: the item name must be lower-case letters, digits and hyphens: ${entry.kind}`,
      );
    }
    if (seen.has(entry.kind)) {
      throw new Error(`${where}: the item ${entry.kind} is written twice`);
    }
    if (builtin.includes(entry.kind)) {
      throw new Error(`${where}: the item ${entry.kind} is a built-in item`);
    }
    const words = entry.value.split(/\s+/u).filter((part) => part !== "");
    if (words.length === 0) {
      throw new Error(`${where}: the item ${entry.kind} has no command`);
    }
    seen.add(entry.kind);
    items.push({ name: entry.kind, command: words });
  }
  return items;
}

/**
 * `.devrepo` の `[items]` の節を読む。目印が無い（公開版の）ときと節が無いときは空。
 * 形の誤りは、行の番号を添えたエラーにする。
 */
export async function loadDevItems(
  root: string,
  builtin: readonly string[],
): Promise<readonly DevItem[]> {
  const repo = await readDevRepo(root);
  if (repo.shape === "public") {
    return [];
  }
  const entries = repo.sections.get("items");
  return entries === undefined ? [] : parseDevItems(entries, builtin);
}

/** `[items]` の1行を、組み込みの項目と同じ形の項目にする。表の What はコマンドそのもの。 */
export function itemOfDevItem(dev: DevItem): Item {
  return {
    name: dev.name,
    what: dev.command.join(" "),
    task: { kind: "command", command: dev.command },
    skipReason: "",
    build: "skip",
  };
}

/** 組み込みの項目の後ろに、`[items]` の項目を節に書いた順で足す。 */
export function withDevItems(items: readonly Item[], devItems: readonly DevItem[]): Item[] {
  return [...items, ...devItems.map(itemOfDevItem)];
}
