// `ward gui-layers` の判定。外部のプロセスは起こさず、一時ディレクトリの小さなツリーで確かめる。
import { deepStrictEqual, strictEqual } from "node:assert";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";

import { check, codeOnly, type Rules } from "./gui-layers.ts";

const TEST_RULES: Rules = {
  src: "src",
  widgets: "widgets",
  widgetDeps: ["palette", "widgets"],
  screens: [
    { dir: "play", view: "PlayView", viewFiles: ["mod.rs", "view.rs"] },
    { dir: "deck", view: "DeckView", viewFiles: ["mod.rs", "view.rs"] },
  ],
};

/** `files` を書いたツリーを作る。 */
async function tree(files: readonly (readonly [string, string])[]): Promise<string> {
  const root = await mkdtemp(join(tmpdir(), "gui-layers-"));
  for (const [path, text] of files) {
    const place = join(root, "src", path);
    await mkdir(dirname(place), { recursive: true });
    await writeFile(place, text);
  }
  return root;
}

/** 決まりを守ったツリー。部品はビューを読まず、ビューの側だけが `Context` を持つ。 */
function clean(): (readonly [string, string])[] {
  return [
    ["widgets/mod.rs", "use crate::palette::Palette;\n"],
    [
      "play/view.rs",
      "pub struct PlayView;\nfn f(cx: &Context<PlayView>) { cx.listener(|_, _: &(), _, _| {}); }\n",
    ],
    [
      "play/row.rs",
      "// PlayView を読まない。\nuse crate::widgets::Ui;\npub fn row(ui: Ui) {}\n#[cfg(test)]\nmod tests {\n    fn host(cx: &Context<Host>) {}\n}\n",
    ],
    ["deck/view.rs", "pub struct DeckView;\n"],
  ];
}

/** ツリーを作って検査し、`パス:行` の並びを返す。 */
async function problems(files: readonly (readonly [string, string])[]): Promise<readonly string[]> {
  const root = await tree(files);
  try {
    const found = await check(root, TEST_RULES);
    return found.map((problem) => `${problem.path}:${problem.line}`);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

await test("a tree that keeps the layers passes", async () => {
  deepStrictEqual(await problems(clean()), []);
});

await test("a part that reads the view or its context fails", async () => {
  const files = clean();
  files.push(["play/tile.rs", "fn tile(view: &PlayView) {}\n"]);
  files.push(["play/leader.rs", "fn leader(cx: &mut Context<Foo>) {}\n"]);
  deepStrictEqual(await problems(files), ["src/play/leader.rs:1", "src/play/tile.rs:1"]);
});

await test("widgets that read a screen fail", async () => {
  const files = clean();
  files.push([
    "widgets/card.rs",
    "use crate::play::Mark;\nuse super::super::x;\nfn f(cx: &Context<A>) {}\n",
  ]);
  deepStrictEqual(await problems(files), [
    "src/widgets/card.rs:1",
    "src/widgets/card.rs:2",
    "src/widgets/card.rs:3",
  ]);
});

await test("a screen that reads another screen fails", async () => {
  const files = clean();
  files.push(["deck/list.rs", "use crate::play::Mark;\n"]);
  deepStrictEqual(await problems(files), ["src/deck/list.rs:1"]);
});

await test("reading core or the card list directly fails", async () => {
  const files = clean();
  files.push(["play/view.rs", "fn f() { cards.catalog(); }\nuse cardsim_core::Seat;\n"]);
  deepStrictEqual(await problems(files), ["src/play/view.rs:1", "src/play/view.rs:2"]);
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
