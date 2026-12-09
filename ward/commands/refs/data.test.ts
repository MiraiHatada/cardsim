// カードのデータの読みと、カード名の部分の取り出し。

import { deepStrictEqual, ok, rejects, strictEqual } from "node:assert";
import { writeFile } from "node:fs/promises";
import { join } from "node:path";
import { test } from "node:test";

import { inKatakanaRun, loadCards, loadExcludedNameParts, nameParts, parseStats } from "./data.ts";
import { runFiles } from "./refs.ts";
import {
  CARD_ID_TABLE,
  NAMED,
  OFFICIAL,
  PRINTINGS,
  QA,
  STYLE,
  cardsJson,
  cleanup,
  tree,
} from "./testing.ts";

await test("every text field of a card is collected", async () => {
  const found = await tree([], { cardsJson: cardsJson() });
  const cards = await loadCards(found.root);
  await cleanup(found);
  const texts = cards.texts.toSorted();
  ok(texts.includes(OFFICIAL));
  ok(texts.includes(STYLE));
  ok(texts.includes(QA));
  ok(texts.includes(NAMED));
});

await test("names are looked up by id, style, reprint and crest", async () => {
  const found = await tree([], { cardsJson: cardsJson() });
  const cards = await loadCards(found.root);
  await cleanup(found);
  deepStrictEqual(cards.names.get(90000001), ["試験精霊"]);
  deepStrictEqual(cards.names.get(90000005), ["検証用の守り手", "検証用の見た目"]);
  deepStrictEqual(cards.names.get(91000001), ["試験精霊"]);
  deepStrictEqual(cards.names.get(90000012), ["クレスト：験試の秘術"]);
});

await test("stats follow the card kind and the printing of a card", async () => {
  const stats = parseStats(`${CARD_ID_TABLE}\n`, `${PRINTINGS}\n`);
  strictEqual(stats.get(90000001), "3コスト 2/2");
  strictEqual(stats.get(90000002), "1コスト スペル");
  strictEqual(stats.get(90000003), "2コスト 2/2");
  strictEqual(stats.get(90000012), "クレスト");
  strictEqual(stats.get(91000001), "3コスト 2/2");
  strictEqual(stats.get(99999999), undefined);
});

await test("a broken row of the card ID table names its line", () => {
  const broken = `${CARD_ID_TABLE}\n90000008 0 2\n`;
  let error: unknown;
  try {
    parseStats(broken, `${PRINTINGS}\n`);
  } catch (caught) {
    error = caught;
  }
  ok(error instanceof Error);
  ok(error.message.includes("card_id_table.txt line 9"), error.message);
});

await test("the exclusion list is read with its reasons", async () => {
  const found = await tree([]);
  await writeFile(
    join(found.root, "ward/rules/excluded-name-parts.txt"),
    "# 見出しの行は飛ばす\n\nライフ\t体力の表示に使う一般の語。\nコア\t演算の単位を指す一般の語。\n",
  );
  const excluded = await loadExcludedNameParts(found.root);
  await cleanup(found);
  deepStrictEqual(excluded, [
    ["ライフ", "体力の表示に使う一般の語。"],
    ["コア", "演算の単位を指す一般の語。"],
  ]);
});

await test("name parts follow the last middle dot and leave out short and whole names", () => {
  deepStrictEqual(nameParts(["旧き天剣・星読み・ホシゾラ"], new Set()), ["ホシゾラ"]);
  deepStrictEqual(
    nameParts(["象牙の塔・コア", "星読み・ホシゾラ", "ホシゾラ", "中黒のない名前"], new Set()),
    [],
  );
  deepStrictEqual(nameParts(["表裏の探偵・ライフ"], new Set(["ライフ"])), []);
  deepStrictEqual(nameParts(["前のコア・ホシゾラ", "後のコア・ホシゾラ"], new Set()), ["ホシゾラ"]);
  strictEqual(inKatakanaRun("アホシゾラ", 1, 5), true);
  strictEqual(inKatakanaRun("連携・ホシゾラ展開", 3, 7), false);
});

await test("a broken cards.json is an error", async () => {
  const found = await tree([], { cardsJson: "{" });
  await rejects(
    runFiles(found.root, found.listed, { list: false, copyLength: 20 }),
    /invalid JSON/u,
  );
  await cleanup(found);
});

await test("invalid UTF-8 in cards.json is an error", async () => {
  const found = await tree([]);
  await writeFile(join(found.root, "data/fetched/cards.json"), Buffer.from([0x7b, 0xff, 0x7d]));
  await rejects(
    runFiles(found.root, found.listed, { list: false, copyLength: 20 }),
    /invalid UTF-8/u,
  );
  await cleanup(found);
});
