// 検査の項目の並び。順番は表の順で、どのチェックアウトでも同じ項目を並べる。
//
// `what` は表の What の欄に出す文。`-j` はどの回でも渡すので欄には書かない。
import type { Scope } from "./test-runner.ts";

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
