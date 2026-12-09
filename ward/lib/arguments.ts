// ward のコマンドの引数の読みの共通の決まり。
//
// `--help` と `-h` は、値を取る引数の値の位置を除いて、使い方を出す。
// 知らない引数は `--help` の位置によらず引数の誤りにする（誤りを先にする）。
import { UsageError } from "./usage.ts";

/**
 * コマンドが受ける引数。名前は `--out` の形で書く。
 * 短い引数は `-j` と書き、長い形も同じ引数として受けるなら `--j` も並べる。
 */
export interface ArgumentNames {
  /** 値を取る引数。 */
  readonly values?: readonly string[];
  /** 値を取るが、次の引数が `-` で始まるときは値を持たない引数（`--changed [<base>]`）。 */
  readonly optionalValues?: readonly string[];
  /** 繰り返してよい値の引数。 */
  readonly lists?: readonly string[];
  /** 値を取らない引数。 */
  readonly flags?: readonly string[];
  /** 位置の引数を受け付けるか。 */
  readonly positionals?: boolean;
}

/** 使い方を求める引数。 */
const HELP_ARGUMENTS: readonly string[] = ["--help", "-h"];

/** 引数の名前（`--out=x` の `--out`、`-j2` の `-j`、位置の引数はそのまま）。 */
function nameOf(argument: string): string {
  const equals = argument.indexOf("=");
  if (argument.startsWith("--")) {
    return equals >= 0 ? argument.slice(0, equals) : argument;
  }
  if (!argument.startsWith("-")) {
    return argument;
  }
  if (equals >= 0) {
    return argument.slice(0, equals);
  }
  // 短い引数は1字。`-j2` は `-j` と値の `2`。
  return argument.length > 2 ? argument.slice(0, 2) : argument;
}

/** 次の引数を値として取るか。`--out=x`・`-j2`・`-j=2` はその引数の中に値を持つ。 */
function takesNextValue(args: readonly string[], index: number, names: ArgumentNames): boolean {
  const argument = args[index] ?? "";
  const name = nameOf(argument);
  if ((names.values ?? []).includes(name) || (names.lists ?? []).includes(name)) {
    return argument.startsWith("--") ? !argument.includes("=") : argument.length === 2;
  }
  if ((names.optionalValues ?? []).includes(name) && !argument.includes("=")) {
    const next = args[index + 1];
    return next !== undefined && !next.startsWith("-");
  }
  return false;
}

/**
 * 知らない引数の最初のもの。無ければ `undefined`。
 * `--help` と `-h` は知っているものとして扱う（使い方は `helpRequested` が見る）。
 */
export function unknownArgument(args: readonly string[], names: ArgumentNames): string | undefined {
  const known = new Set([
    ...(names.values ?? []),
    ...(names.optionalValues ?? []),
    ...(names.lists ?? []),
    ...(names.flags ?? []),
    ...HELP_ARGUMENTS,
  ]);
  for (let index = 0; index < args.length; index += 1) {
    const argument = args[index] ?? "";
    if (argument === "--") {
      return undefined;
    }
    const name = nameOf(argument);
    if (!known.has(name)) {
      if (names.positionals === true && !argument.startsWith("-")) {
        continue;
      }
      return argument;
    }
    if (takesNextValue(args, index, names)) {
      // 次の引数はこの引数の値。`--help` でも使い方にしない。
      index += 1;
    }
  }
  return undefined;
}

/** 使い方を出すか。値を取る引数の値の位置にある `--help` は値として読む。 */
export function helpRequested(args: readonly string[], names: ArgumentNames): boolean {
  for (let index = 0; index < args.length; index += 1) {
    const argument = args[index] ?? "";
    if (argument === "--") {
      return false;
    }
    if (HELP_ARGUMENTS.includes(argument)) {
      return true;
    }
    if (takesNextValue(args, index, names)) {
      // 次の引数はこの引数の値。
      index += 1;
    }
  }
  return false;
}

/**
 * 引数の形を確かめる。知らない引数は `UsageError` にし、使い方を出すなら `"usage"` を返す。
 * 呼び手は `"usage"` のときに使い方を標準出力へ出して0で終わる。
 */
export function checkArgumentNames(
  args: readonly string[],
  names: ArgumentNames,
  usage: string,
): "ok" | "usage" {
  const unknown = unknownArgument(args, names);
  if (unknown !== undefined) {
    throw new UsageError(`unknown argument: ${unknown}`, usage);
  }
  return helpRequested(args, names) ? "usage" : "ok";
}

/**
 * コマンドの入口で引数の形を確かめる。使い方なら使い方を標準出力に出して0、
 * 知らない引数ならメッセージと使い方を標準エラーに出して2を返す。本文を読むなら `undefined`。
 */
export function startCommand(
  args: readonly string[],
  names: ArgumentNames,
  usage: string,
): number | undefined {
  let checked: "ok" | "usage";
  try {
    checked = checkArgumentNames(args, names, usage);
  } catch (error) {
    if (error instanceof UsageError) {
      console.error(error.message);
      console.error(usage);
      return 2;
    }
    throw error;
  }
  if (checked === "usage") {
    console.log(usage);
    return 0;
  }
  return undefined;
}
