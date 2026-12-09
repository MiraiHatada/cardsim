// ward の入口の引数の扱い。引数を取らないコマンドも、使い方を求める引数だけなら0で終わる。
import { deepStrictEqual, strictEqual } from "node:assert";
import { test } from "node:test";

import { run } from "./cli.ts";

await test("a command without arguments shows its usage", async () => {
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
    strictEqual(await run(["data-tests", "--help"]), 0);
    strictEqual(await run(["data-tests", "-h"]), 0);
    strictEqual(await run(["eol", "--bogus", "--help"]), 2);
  } finally {
    console.log = log;
    console.error = error;
  }
  deepStrictEqual(out, ["usage: pnpm ward data-tests", "usage: pnpm ward data-tests"]);
  deepStrictEqual(err.slice(0, 1), ["unknown argument: --bogus"]);
});
