// `ward raw-fields` の読みと数え上げ。外部のプロセスは起こさず、JSONの本文を読む。
import { ok, strictEqual } from "node:assert";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { isRecord } from "../lib/json.ts";
import {
  collectFields,
  fieldJson,
  formatTenths,
  run,
  writeTable,
  type Field,
} from "./raw-fields.ts";

/** テストのJSONを読む。 */
function json(text: string): unknown {
  const value: unknown = JSON.parse(text);
  return value;
}

/** 集計の表。 */
function table(data: unknown): string {
  return writeTable(collectFields(data));
}

/** 表のパスの行。 */
function line(text: string, path: string): string {
  const found = text.split("\n").find((row) => row.startsWith(`${path}\t`));
  return found ?? "";
}

/** パスの集計。 */
function field(fields: Map<string, Field>, path: string): Field {
  const found = fields.get(path);
  if (found === undefined) {
    throw new Error(`no field ${path}`);
  }
  return found;
}

/** 出力先に入力を指定すると、取得したJSONを上書きせずに断る。 */
await test("the json output must not overwrite the input", async () => {
  const dir = await mkdtemp(join(tmpdir(), "raw-fields-"));
  try {
    const input = join(dir, "input.json");
    await writeFile(input, '{"a":1}');
    strictEqual(await run(dir, [input, "--json", input]), 2);
    strictEqual(await readFile(input, "utf8"), '{"a":1}');
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

await test("argument errors exit with 2 and a missing file exits with 1", async () => {
  const dir = await mkdtemp(join(tmpdir(), "raw-fields-"));
  try {
    strictEqual(await run(dir, []), 2);
    strictEqual(await run(dir, ["a.json", "b.json"]), 2);
    strictEqual(await run(dir, ["a.json", "--unknown"]), 2);
    strictEqual(await run(dir, [join(dir, "missing.json")]), 1);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});

/** 引数の誤りは、使い方の行を付けずに1行だけ出す。 */
await test("argument errors print only the message", async () => {
  const messages: string[] = [];
  const original = console.error;
  try {
    console.error = (message?: unknown) => {
      messages.push(String(message));
    };
    strictEqual(await run("", []), 2);
    strictEqual(await run("", ["a.json", "b.json"]), 2);
  } finally {
    console.error = original;
  }
  strictEqual(messages.join("\n"), "a JSON file is required\nunknown argument: b.json");
});

await test("numeric keys collapse to one path", () => {
  const data = json('{"cards":{"101":{"name":"A"},"102":{"name":"B"},"103":{"name":"C"}}}');
  const fields = collectFields(data);
  strictEqual(field(fields, "cards.*").count, 3);
  strictEqual(field(fields, "cards.*").types.get("object"), 3);
  strictEqual(fields.has("cards.101"), false);
  strictEqual(fields.has("cards.102"), false);
  strictEqual(field(fields, "cards.*.name").count, 3);
  strictEqual(field(fields, "cards.*.name").values.size, 3);
});

await test("a path counts its parent and its own types", () => {
  const data = json(
    '{"cards":{"101":{"cost":1,"tags":["x","y"],"evo":[]},"102":{"cost":1,"tags":[],"evo":{"life":2}}}}',
  );
  const fields = collectFields(data);
  strictEqual(field(fields, "cards.*").count, 2);
  strictEqual(field(fields, "cards.*.cost").count, 2);
  strictEqual(field(fields, "cards.*.cost").values.size, 1);
  strictEqual(field(fields, "cards.*.tags").count, 2);
  strictEqual(field(fields, "cards.*.tags[]").count, 2);
  strictEqual(field(fields, "cards.*.tags[]").types.get("string"), 2);
  // 配列とオブジェクトの両方が来る欄は、型の内訳に両方出る。
  strictEqual(field(fields, "cards.*.evo").count, 2);
  strictEqual(field(fields, "cards.*.evo").types.get("array"), 1);
  strictEqual(field(fields, "cards.*.evo").types.get("object"), 1);
  // 空の配列でも要素のパスを0件で出す。
  strictEqual(field(fields, "cards.*.evo[]").count, 0);
  strictEqual(field(fields, "cards.*.evo.life").count, 1);

  const text = table(data);
  ok(line(text, "cards.*.cost").includes("\t2\t2\t100.0%\tnumber 2\t1\t"));
  ok(line(text, "cards.*.evo[]").includes("\t0\t2\t0.0%\t\t0\t"));
});

await test("an array element counts each element", () => {
  const data = json('{"list":[{"x":1},{"x":2},{"x":3}]}');
  const fields = collectFields(data);
  strictEqual(field(fields, "list").count, 1);
  strictEqual(field(fields, "list[]").count, 3);
  strictEqual(field(fields, "list[].x").count, 3);
  ok(line(table(data), "list[]").includes("\t3\t1\t300.0%\tobject 3"));
});

await test("string values are shortened in the listing", () => {
  const long = "0123456789abcdefghij";
  const data = json(`{"text":"${long}"}`);
  const row = line(table(data), "text");
  ok(row.includes("0123456789abcdef…=1"), row);
  ok(!row.includes("ghij"), row);
  strictEqual(field(collectFields(data), "text").stringLengths?.[0], 20);
  strictEqual(field(collectFields(data), "text").stringLengths?.[1], 20);
});

await test("many values show ranges instead of a list", () => {
  const numbers = Array.from({ length: 20 }, (_, index) => String(index));
  const strings = Array.from({ length: 20 }, (_, index) => `"${"x".repeat(index)}"`);
  const data = json(`{"numbers":[${numbers.join(",")}],"strings":[${strings.join(",")}]}`);
  const text = table(data);
  ok(line(text, "numbers[]").includes("\t20\t1\t2000.0%\tnumber 20\t20\tnumber 0..19"));
  ok(line(text, "strings[]").includes("string len 0..19"));
  ok(!line(text, "numbers[]").includes("0=1"));
});

await test("a scalar root is reported", () => {
  const fields = collectFields(json('"x"'));
  strictEqual(field(fields, "$").count, 1);
  strictEqual(field(fields, "$").types.get("string"), 1);
});

/** 配列を `unknown` の並びとして読む。 */
function unknownItems(value: unknown): readonly unknown[] {
  return Array.isArray(value) ? value.map((item: unknown) => item) : [];
}

await test("the json output has one entry per path", () => {
  const data = json('{"a":{"101":1,"102":2,"103":2}}');
  const fields = collectFields(data);
  const value = fieldJson("a.*", field(fields, "a.*"), fields);
  strictEqual(value["path"], "a.*");
  strictEqual(value["count"], 3);
  strictEqual(value["parent"], 1);
  strictEqual(value["distinct"], 2);
  const values = unknownItems(value["values"]);
  const first = values[0];
  const second = values[1];
  ok(isRecord(first));
  ok(isRecord(second));
  strictEqual(first["value"], "1");
  strictEqual(first["count"], 1);
  strictEqual(second["value"], "2");
  strictEqual(second["count"], 2);
});

/** JSONの欄の並びは、数値と文字列の範囲の有無で変わらない。 */
await test("the json fields keep their order", () => {
  const data = json('{"items":[{"n":1,"s":"a"},{"n":2,"s":"bb"}]}');
  const fields = collectFields(data);
  const number = fieldJson("items[].n", field(fields, "items[].n"), fields);
  strictEqual(
    Object.keys(number).join(","),
    "count,distinct,number_max,number_min,parent,path,ratio,types,values",
  );
  const text = fieldJson("items[].s", field(fields, "items[].s"), fields);
  strictEqual(
    Object.keys(text).join(","),
    "count,distinct,parent,path,ratio,string_length_max,string_length_min,types,values",
  );
});

/** 数値は文字の順ではなく数の順に並べる（`10` が `2` の後ろ）。 */
await test("numbers are listed in numeric order", () => {
  const text = table(json('{"cost":[2,10,1,3]}'));
  ok(line(text, "cost[]").includes("\t4\t1\t400.0%\tnumber 4\t4\t1=1 2=1 3=1 10=1"));
});

/** 真偽値と数値と文字列が混ざる欄は、型ごとにまとめて並べる。 */
await test("mixed types are listed by type", () => {
  const text = table(json('{"x":[true,7,"a",false]}'));
  ok(
    line(text, "x[]").endsWith(
      "\t4\t1\t400.0%\tbool 2, number 1, string 1\t4\tfalse=1 true=1 7=1 a=1",
    ),
  );
});

/** カードIDのような数字だけのキーが `*` にまとまることを、JSONの出力でも確かめる。 */
await test("numeric keys collapse in the json output too", () => {
  const data = json('{"cards":{"101":{"name":"A"},"102":{"name":"B"}}}');
  const fields = collectFields(data);
  const value = fieldJson("cards.*.name", field(fields, "cards.*.name"), fields);
  strictEqual(value["count"], 2);
  strictEqual(value["parent"], 2);
  strictEqual(value["ratio"], 1);
  const types = value["types"];
  ok(isRecord(types));
  strictEqual(types["string"], 2);
});

await test("a ratio that is exactly half a tenth rounds to the even tenth", () => {
  // 期待値は Rust の `format!("{:.1}", v)` の出力から写した（半分ちょうどは偶数の側、`0.05` は正確には半分より大きい）。
  const cases: readonly (readonly [number, string])[] = [
    [6.25, "6.2"],
    [0.25, "0.2"],
    [0.05, "0.1"],
    [0.15, "0.1"],
    [0.35, "0.3"],
    [37.5, "37.5"],
    [(2 / 3) * 100, "66.7"],
  ];
  for (const [value, expected] of cases) {
    strictEqual(formatTenths(value), expected, String(value));
  }
});
