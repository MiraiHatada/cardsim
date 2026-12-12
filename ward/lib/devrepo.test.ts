// `.devrepo` の読み：目印の有無、節の形、行の読み。
import { deepStrictEqual, rejects, strictEqual, throws } from "node:assert";
import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { CANONICAL_DIRECTORY } from "../commands/refs/patterns.ts";
import { runFiles } from "../commands/refs/refs.ts";
import { cleanup, devRepoText, INTERNAL, tree } from "../commands/refs/testing.ts";
import { refsWords } from "../commands/refs/words-read.ts";
import {
  DEVELOPMENT_MARK,
  devrepoLines,
  parseDevRepo,
  readDevRepo,
  type Sections,
} from "./devrepo.ts";

await test("devrepo lines drop notes and blank lines and keep line numbers", () => {
  const text = "# 注\n\n[check]\nnothing\tdev/  \n  # 字下げした行は注ではない\n";
  deepStrictEqual(devrepoLines(text), [
    { text: "[check]", line: 3 },
    { text: "nothing\tdev/  ", line: 4 },
    { text: "  # 字下げした行は注ではない", line: 5 },
  ]);
});

await test("devrepo lines accept CRLF and a file without a final newline", () => {
  deepStrictEqual(devrepoLines("# 注\r\n[refs]\r\nroot-document\tAGENTS.md"), [
    { text: "[refs]", line: 2 },
    { text: "root-document\tAGENTS.md", line: 3 },
  ]);
});

await test("a devrepo without the mark has no sections", async () => {
  const found = await tree([], { publicShape: true, cardsJson: null });
  const repo = await readDevRepo(found.root);
  await cleanup(found);
  deepStrictEqual(repo, { shape: "public", sections: undefined });
});

await test("a devrepo is read into sections of a kind and a value", () => {
  const sections: Sections = parseDevRepo(
    ["# 注", "", "[refs]", "internal-directory\tprivate/", "avoided-word-ascii\t sp ace ", ""].join(
      "\n",
    ),
  );
  const entries = sections.get("refs") ?? [];
  strictEqual(entries.length, 2);
  deepStrictEqual(entries[0], { kind: "internal-directory", value: "private/", line: 4 });
  deepStrictEqual(entries[1], { kind: "avoided-word-ascii", value: " sp ace ", line: 5 });
});

await test("the items section is known and read like the other sections", () => {
  const sections = parseDevRepo("[items]\nyard\trun check\n");
  deepStrictEqual(sections.get("items"), [{ kind: "yard", value: "run check", line: 2 }]);
});

await test("a devrepo with a shape error names the line", () => {
  for (const [text, expected] of [
    ["[other]\nkind\tvalue\n", /:1: unknown section/u],
    ["[refs]\nkind\tvalue\n[refs]\n", /:3: the section \[refs\] is written twice/u],
    ["kind\tvalue\n[refs]\n", /:1: a line before the first section header/u],
    ["[refs]\nkind value\n", /:2: write a kind and a value separated by a tab/u],
  ] as const) {
    throws(() => parseDevRepo(text), expected);
  }
});

await test("a devrepo without the refs section is an error", async () => {
  const found = await tree([]);
  await writeFile(join(found.root, DEVELOPMENT_MARK), "# 注\n");
  await rejects(runFiles(found.root, found.listed, { list: false, copyLength: 20 }), {
    message: /no \[refs\] section/u,
  });
  await cleanup(found);
});

await test("the refs section needs every kind", () => {
  throws(() => refsWords(parseDevRepo("# 注\n")), /no \[refs\] section/u);
  throws(
    () => refsWords(parseDevRepo("[refs]\nunknown\tx\n")),
    /unknown kind in \[refs\]: unknown/u,
  );
  // 正規の文書のディレクトリは語ではないので、この種類は知らない。
  throws(
    () => refsWords(parseDevRepo(`[refs]\ncanonical-directory\t${CANONICAL_DIRECTORY}\n`)),
    /unknown kind in \[refs\]: canonical-directory/u,
  );
  // 1行だけの種類。
  const missingOne = devRepoText().replace("avoided-word-dotted\tQ\\.Z\\.X\\.\n", "");
  throws(() => refsWords(parseDevRepo(missingOne)), /has no avoided-word-dotted/u);
  // 複数行の種類（1行も無いこと）。
  const missingMany = devRepoText().replace(/task-area\t(?:ZED|QUX)\n/gu, "");
  throws(() => refsWords(parseDevRepo(missingMany)), /has no task-area/u);
});

await test("a single kind written twice and an empty value are errors", () => {
  // 1行だけの種類の2行目。黙ってどちらかを選ばない。
  const twice = devRepoText().replace(
    `internal-directory\t${INTERNAL}\n`,
    `internal-directory\t${INTERNAL}\ninternal-directory\tother/\n`,
  );
  throws(() => refsWords(parseDevRepo(twice)), /:5: internal-directory is written more than once/u);
  // 空の値は空の選択肢になって何にでも当たる。1行だけの種類と複数行の種類の両方。
  const emptyOne = devRepoText().replace(`internal-directory\t${INTERNAL}`, "internal-directory\t");
  throws(() => refsWords(parseDevRepo(emptyOne)), /:4: the value of internal-directory is empty/u);
  const emptyMany = devRepoText().replace("[refs]\n", "[refs]\ntask-area\t\n");
  throws(() => refsWords(parseDevRepo(emptyMany)), /:4: the value of task-area is empty/u);
});

await test("a value keeps the spaces around it", () => {
  const text = devRepoText().replace(
    "internal-directory\tprivate/",
    "internal-directory\t private/ ",
  );
  const words = refsWords(parseDevRepo(text));
  strictEqual(words.internalDirectory, " private/ ");
});
