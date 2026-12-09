// 引数の名前の検査と、使い方を出すかのテスト。
import { deepStrictEqual, strictEqual, throws } from "node:assert";
import { test } from "node:test";

import { checkArgumentNames, helpRequested, startCommand, unknownArgument } from "./arguments.ts";
import { UsageError } from "./usage.ts";

/** 検査に使う引数の名前。 */
const NAMES = { values: ["--out"], flags: ["--verify"] } as const;

await test("the help arguments are not unknown", () => {
  strictEqual(unknownArgument(["--help"], NAMES), undefined);
  strictEqual(unknownArgument(["-h"], NAMES), undefined);
  strictEqual(helpRequested(["--help"], NAMES), true);
  strictEqual(helpRequested(["-h"], NAMES), true);
});

await test("an unknown argument is an error whatever the place of help", () => {
  for (const args of [
    ["--bogus", "--help"],
    ["--help", "--bogus"],
    ["--out", "o", "--bogus", "-h"],
  ]) {
    throws(() => checkArgumentNames(args, NAMES, "usage: a"), UsageError, args.join(" "));
  }
  strictEqual(checkArgumentNames(["--out", "o"], NAMES, "usage: a"), "ok");
});

await test("a help in the value of an argument is read as a value", () => {
  strictEqual(helpRequested(["--out", "--help"], NAMES), false);
  strictEqual(checkArgumentNames(["--out", "--help"], NAMES, "usage: a"), "ok");
  strictEqual(helpRequested(["--out=--help"], NAMES), false);
  strictEqual(helpRequested(["--out", "o", "--help"], NAMES), true);
});

await test("positionals are taken unless they start with a dash", () => {
  const names = { positionals: true } as const;
  strictEqual(unknownArgument(["a.txt", "b=c.txt"], names), undefined);
  strictEqual(unknownArgument(["-x"], names), "-x");
  strictEqual(unknownArgument(["--", "--help"], names), undefined);
  strictEqual(helpRequested(["--", "--help"], names), false);
});

await test("a value that starts with a dash is skipped before the next argument", () => {
  // 値の位置の次にある `--help` は使い方。値そのものは本文の読み手が断る。
  strictEqual(helpRequested(["--out", "-x", "--help"], NAMES), true);
});

await test("an optional value is read only when it does not start with a dash", () => {
  const names = { optionalValues: ["--changed"] } as const;
  strictEqual(unknownArgument(["--changed", "main"], names), undefined);
  strictEqual(helpRequested(["--changed", "--help"], names), true);
  strictEqual(helpRequested(["--changed", "main", "--help"], names), true);
  strictEqual(unknownArgument(["--changed", "--bogus"], names), "--bogus");
  strictEqual(unknownArgument(["--changed=main", "extra"], names), "extra");
});

await test("a help in the value of a repeated argument is read as a value", () => {
  const names = { lists: ["--allow"] } as const;
  strictEqual(unknownArgument(["--allow", "--help"], names), undefined);
  strictEqual(helpRequested(["--allow", "--help"], names), false);
  strictEqual(checkArgumentNames(["--allow", "--help"], names, "usage: a"), "ok");
  strictEqual(helpRequested(["--allow=a", "--help"], names), true);
  strictEqual(helpRequested(["--allow", "a", "-h"], names), true);
});

await test("startCommand shows the usage and returns the exit code", () => {
  const out: string[] = [];
  const err: string[] = [];
  const log = console.log;
  const error = console.error;
  console.log = (message?: unknown) => {
    out.push(String(message));
  };
  console.error = (message?: unknown) => {
    err.push(String(message));
  };
  try {
    strictEqual(startCommand(["--help"], NAMES, "usage: a"), 0);
    strictEqual(startCommand(["--bogus", "--help"], NAMES, "usage: a"), 2);
    strictEqual(startCommand(["--out", "o"], NAMES, "usage: a"), undefined);
  } finally {
    console.log = log;
    console.error = error;
  }
  deepStrictEqual(out, ["usage: a"]);
  deepStrictEqual(err, ["unknown argument: --bogus", "usage: a"]);
});
