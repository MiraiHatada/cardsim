// ward：サブコマンドの並びと入口。
import { resolve } from "node:path";

import { applyCargoEnv, loadCargoEnv } from "./lib/cargo-env.ts";
import { describeError } from "./lib/json.ts";
import { run as runCheck } from "./commands/check/check.ts";
import { run as runCrateDeps } from "./commands/crate-deps.ts";
import { run as runCrateGraph } from "./commands/crate-graph.ts";
import { run as runDataTests } from "./commands/data-tests/data-tests.ts";
import { run as runEol } from "./commands/eol.ts";
import { run as runFuzz } from "./commands/fuzz.ts";
import { run as runGuiLayers } from "./commands/gui-layers.ts";
import { run as runJaStyle } from "./commands/ja-style/ja-style.ts";
import { run as runNpmDeps } from "./commands/npm-deps.ts";
import { run as runRawDiff } from "./commands/raw-diff/raw-diff.ts";
import { run as runRawFields } from "./commands/raw-fields.ts";
import { run as runRefs } from "./commands/refs/refs.ts";
import { run as runScripts } from "./commands/scripts.ts";
import { run as runWarm } from "./commands/warm.ts";

/** サブコマンド。 */
interface Command {
  readonly name: string;
  readonly summary: string;
  /** コマンド自身が引数を読むか。読まないコマンドに引数が付いたら2。 */
  readonly takesArguments: boolean;
  readonly run: (root: string, args: readonly string[]) => Promise<number>;
}

const COMMANDS: readonly Command[] = [
  {
    name: "check",
    summary: "run every check and print a table of the results",
    takesArguments: true,
    run: (root, args) => runCheck(root, args, "check"),
  },
  {
    name: "crate-deps",
    summary: "check the direct dependencies of a Cargo workspace against the allowed list",
    takesArguments: true,
    run: (root, args) => runCrateDeps(root, args),
  },
  {
    name: "crate-graph",
    summary: "write or check the crate graph of the root workspace",
    takesArguments: true,
    run: (root, args) => runCrateGraph(root, args),
  },
  {
    name: "data-tests",
    summary: "check that test files that read the data carry the fetched_ or captured_ prefix",
    takesArguments: false,
    run: (root) => runDataTests(root),
  },
  {
    name: "eol",
    summary:
      "check that tracked text files end with a newline and have no disallowed control characters",
    takesArguments: false,
    run: (root) => runEol(root),
  },
  {
    name: "fullcheck",
    summary: "run every check, including the heavy test programs, and print a table of the results",
    takesArguments: true,
    run: (root, args) => runCheck(root, args, "fullcheck"),
  },
  {
    name: "fuzz",
    summary: "run the long rule fuzz in release and keep its logs under out/fuzz",
    takesArguments: true,
    run: (root, args) => runFuzz(root, args),
  },
  {
    name: "gui-layers",
    summary: "check the direction of the dependencies of the screen code",
    takesArguments: false,
    run: (root) => runGuiLayers(root),
  },
  {
    name: "ja-style",
    summary: "check the style of the Japanese in the changes",
    takesArguments: true,
    run: (root, args) => runJaStyle(root, args),
  },
  {
    name: "npm-deps",
    summary: "check the direct dependencies and the licenses of all the dependencies",
    takesArguments: true,
    run: (root, args) => runNpmDeps(root, args),
  },
  {
    name: "raw-diff",
    summary: "diff two versions of the fetched primary sources",
    takesArguments: true,
    run: (root, args) => runRawDiff(root, args),
  },
  {
    name: "raw-fields",
    summary: "count the fields of a fetched JSON file",
    takesArguments: true,
    run: (root, args) => runRawFields(root, args),
  },
  {
    name: "refs",
    summary: "check that code cites only canonical documents and copies are marked",
    takesArguments: true,
    run: (root, args) => runRefs(root, args),
  },
  {
    name: "scripts",
    summary: "check the effect texts against the scripts with the card data",
    takesArguments: true,
    run: (root, args) => runScripts(root, args),
  },
  {
    name: "warm",
    summary: "build what the loop's warm-up builds, without running tests",
    takesArguments: true,
    run: (root, args) => runWarm(root, args),
  },
];

/** 一覧を求める引数。 */
const HELP_ARGUMENTS: readonly string[] = ["--help", "-h", "help"];

/** 使えるコマンドの一覧。 */
function usage(): string {
  const lines = ["usage: pnpm ward <command>", "commands:"];
  for (const command of COMMANDS) {
    lines.push(`  ${command.name.padEnd(12)}${command.summary}`);
  }
  return lines.join("\n");
}

/** 使い方を求める引数か。 */
function isHelpArgument(argument: string): boolean {
  return argument === "--help" || argument === "-h";
}

/**
 * サブコマンドを選んで回し、終了コードを返す。知らないコマンドは2。
 * 一覧を求めたときは標準出力に出して0（0でないと pnpm が失敗の行を足す）。
 * コマンドが無いのは呼び手の誤りなので2（組み立て損ねた呼び出しを通過にしない）。
 */
export async function run(args: readonly string[]): Promise<number> {
  const [name] = args;
  if (name === undefined) {
    console.error(usage());
    return 2;
  }
  if (HELP_ARGUMENTS.includes(name)) {
    console.log(usage());
    return 0;
  }
  const command = COMMANDS.find((candidate) => candidate.name === name);
  if (command === undefined) {
    console.error(`unknown command: ${name}`);
    console.error(usage());
    return 2;
  }
  if (!command.takesArguments && args.length > 1) {
    const rest = args.slice(1);
    // 引数を取らないコマンドも、使い方を求める引数だけなら使い方を出す。
    if (rest.every(isHelpArgument)) {
      console.log(`usage: pnpm ward ${command.name}`);
      return 0;
    }
    // 知らない引数は、`--help` があっても先に誤りにする。
    console.error(`unknown argument: ${rest.find((argument) => !isHelpArgument(argument)) ?? ""}`);
    console.error(usage());
    return 2;
  }
  // `ward/` はリポジトリのルートの下にある。
  const root = resolve(import.meta.dirname, "..");
  // cargo が子に渡す既定値を、ここから起こす子にも同じように渡す。
  try {
    applyCargoEnv(process.env, await loadCargoEnv(root));
  } catch (error) {
    console.error(describeError(error));
    return 2;
  }
  return command.run(root, args.slice(1));
}
