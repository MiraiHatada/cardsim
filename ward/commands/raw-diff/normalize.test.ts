// HTMLの平坦化・実体参照・White_Space の扱い。
import { deepEqual, strictEqual } from "node:assert";
import { test } from "node:test";

import { leadingKeywords } from "./diff.ts";
import { htmlUnescape, plainHtml, stripTags } from "./normalize.ts";

await test("html is flattened", () => {
  strictEqual(
    plainHtml("敵に<br>2ダメージ。<p>次</p><p>次</p>&amp;"),
    "敵に\n2ダメージ。次\n次\n&",
  );
  strictEqual(stripTags("<color=Keyword>守護</color>"), "守護");
});

await test("entities are unescaped and unknown names stay", () => {
  strictEqual(htmlUnescape("&amp;&lt;&gt;&quot;&apos;&nbsp;"), "&<>\"'\u00a0");
  strictEqual(htmlUnescape("&#65;&#x42;&#X43;&#x1F600;"), "ABC😀");
  strictEqual(
    htmlUnescape("&unknown; &#xZZ; &#1114112; &#xD800;"),
    "&unknown; &#xZZ; &#1114112; &#xD800;",
  );
  strictEqual(htmlUnescape("&amp"), "&amp");
});

await test("trimming uses the Unicode White_Space set", () => {
  // U+FEFF（BOM）は White_Space ではないので残り、U+0085（NEL）は White_Space なので落ちる。
  strictEqual(plainHtml("\uFEFF本文\u0085"), "\uFEFF本文");
  deepEqual(leadingKeywords("【守護】\u0085【疾走】"), ["守護", "疾走"]);
  deepEqual(leadingKeywords("【守護】\uFEFF【疾走】"), ["守護"]);
});

await test("br with a White_Space character is a line break", () => {
  strictEqual(plainHtml("A<br\u0085>B"), "A\nB");
  strictEqual(plainHtml("A<br\uFEFF>B"), "AB");
});
