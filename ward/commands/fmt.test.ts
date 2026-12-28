// `ward fmt` の crate の組の分け方と引数。外部のプロセスは起こさない。
import { deepStrictEqual, throws } from "node:assert";
import { test } from "node:test";

import { batches, formatArguments, readPackages } from "./fmt.ts";

/** パスごとに、先頭の `\\?\` と引用符と空白の7文字を足して数える。 */
await test("a package counts the characters of the paths of its targets", () => {
  const metadata = {
    packages: [
      { name: "a", targets: [{ src_path: "12345" }, { src_path: "123" }] },
      { name: "b", targets: [] },
    ],
  };
  deepStrictEqual(readPackages(metadata), [
    { name: "a", characters: 22 },
    { name: "b", characters: 0 },
  ]);
});

/** 読めないパスを0文字と数えて黙って通さない。 */
await test("a target without a path is an error", () => {
  throws(() => readPackages({ packages: [{ name: "a", targets: [{}] }] }), /a without src_path/u);
});

/** 組は上限ちょうどまで詰め、並びを保ち、どの crate も1回だけ入る。 */
await test("the packages are split in order at the limit", () => {
  const packages = [
    { name: "a", characters: 4 },
    { name: "b", characters: 6 },
    { name: "c", characters: 1 },
    { name: "too-long", characters: 11 },
    { name: "d", characters: 2 },
  ];
  deepStrictEqual(batches(packages, 10), [["a", "b"], ["c"], ["too-long"], ["d"]]);
  deepStrictEqual(batches([], 10), []);
});

await test("the arguments name every package of the batch", () => {
  deepStrictEqual(formatArguments(["a", "b"], true), ["fmt", "-p", "a", "-p", "b", "--check"]);
  deepStrictEqual(formatArguments(["a"], false), ["fmt", "-p", "a"]);
});
