// `ward gui-layers` の判定。外部のプロセスは起こさず、一時ディレクトリの小さなツリーで確かめる。
import { deepStrictEqual, rejects, strictEqual } from "node:assert";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";

import { check, codeOnly } from "./gui-layers.ts";

/** `files` を書いたツリーを作って検査し、`パス:行` の並びを返す。 */
async function problems(files: Readonly<Record<string, string>>): Promise<readonly string[]> {
  const root = await mkdtemp(join(tmpdir(), "gui-layers-"));
  try {
    await mkdir(join(root, "crates"));
    for (const [path, text] of Object.entries(files)) {
      const place = join(root, "crates", path);
      await mkdir(dirname(place), { recursive: true });
      await writeFile(place, text);
    }
    return (await check(root)).map((problem) => `${problem.path}:${problem.line}`);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

await test("every screen crate is checked and the others are not", async () => {
  const leak = "fn f() {}\nfn g() { cards.catalog(); }\n";
  deepStrictEqual(
    await problems({
      "gui/src/main.rs": leak,
      "gui-play/src/board/row.rs": leak,
      "guix/src/lib.rs": leak,
      "app/src/lib.rs": leak,
    }),
    ["crates/gui/src/main.rs:2", "crates/gui-play/src/board/row.rs:2"],
  );
});

await test("each way to the hidden information fails", async () => {
  for (const line of [
    "use cardsim_core::Seat;",
    "session.game();",
    "game.legal_actions(db);",
    "describe_action(a);",
    "cards.catalog();",
    "cards.db();",
  ]) {
    deepStrictEqual(await problems({ "gui/src/main.rs": line }), ["crates/gui/src/main.rs:1"]);
  }
  deepStrictEqual(await problems({ "gui/src/main.rs": "// session.game()\nf();\n" }), []);
});

await test("a repository without a screen crate is an error", async () => {
  await rejects(problems({ "app/src/lib.rs": "" }), /no screen crate/u);
});
await test("comments and test items are not counted but strings are", () => {
  const source =
    '// cardsim_core\nfn f() { let _ = "cardsim_core"; }\n#[cfg(test)]\nmod tests { fn g() { cardsim_core(); } }\n';
  const lines = codeOnly(source).split("\n");
  strictEqual(lines[0]?.trim(), "");
  strictEqual(lines[1]?.includes("cardsim_core"), true);
  strictEqual(lines[2]?.trim(), "");
  strictEqual(lines[3]?.trim(), "");
});
