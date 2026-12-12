// `.devrepo` の `[items]`：開発のリポジトリにだけある検査の項目の読み、組み込みの項目への足し方、`--changed` の選ばれ方。
import { deepStrictEqual, ok, strictEqual, throws } from "node:assert";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { DEVELOPMENT_MARK, type Entry } from "../../lib/devrepo.ts";
import { Graph, PLACES, loadCheckPlaces, loadPlaces, plan } from "./changed.ts";
import { applyPlan, run } from "./check.ts";
import { type DevItem, checkItems, loadDevItems, parseDevItems, withDevItems } from "./items.ts";

/** 組み込みの項目の名前。 */
const BUILTIN: readonly string[] = checkItems("main").map((item) => item.name);

/** `[items]` の1行。 */
function entry(kind: string, value: string, line: number): Entry {
  return { kind, value, line };
}

/** テストの一時ディレクトリに `.devrepo` を置き、そのディレクトリで `body` を走らせる。`text` が `null` なら置かない（公開版の形）。 */
async function inTemporaryRepo(
  text: string | null,
  body: (root: string) => Promise<void>,
): Promise<void> {
  const root = await mkdtemp(join(tmpdir(), "ward-dev-items-"));
  if (text !== null) {
    await writeFile(join(root, DEVELOPMENT_MARK), text);
  }
  try {
    await body(root);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

/** `a` パッケージだけのワークスペース。 */
function smallGraph(): Graph {
  return Graph.fromMetadata("C:\\w", {
    packages: [
      {
        name: "a",
        manifest_path: "C:\\w\\a\\Cargo.toml",
        targets: [{ kind: ["lib"] }],
        dependencies: [],
      },
    ],
  });
}

/** 項目名から項目を引く。 */
function itemNamed(
  items: readonly { readonly name: string; readonly skipReason: string }[],
  name: string,
) {
  return items.find((item) => item.name === name);
}

await test("the items section reads a name and the command of each line", () => {
  deepStrictEqual(
    parseDevItems(
      [entry("yard", "pnpm --silent yard check", 3), entry("vase", "uv run pytest", 4)],
      BUILTIN,
    ),
    [
      { name: "yard", command: ["pnpm", "--silent", "yard", "check"] },
      { name: "vase", command: ["uv", "run", "pytest"] },
    ],
  );
});

await test("an item with a bad name, a built-in name, a repeat or no command is an error", () => {
  const cases: readonly (readonly [readonly Entry[], RegExp])[] = [
    [
      [entry("Yard", "run", 3)],
      /:3: the item name must be lower-case letters, digits and hyphens: Yard/u,
    ],
    [
      [entry("yard_test", "run", 3)],
      /:3: the item name must be lower-case letters, digits and hyphens: yard_test/u,
    ],
    [[entry("fmt", "run", 5)], /:5: the item fmt is a built-in item/u],
    [[entry("yard", "run", 3), entry("yard", "other", 4)], /:4: the item yard is written twice/u],
    [[entry("yard", "  ", 3)], /:3: the item yard has no command/u],
    [[entry("yard", "", 3)], /:3: the item yard has no command/u],
  ];
  for (const [entries, pattern] of cases) {
    throws(() => parseDevItems(entries, BUILTIN), pattern);
  }
});

await test("a development checkout without the items section has no items", async () => {
  await inTemporaryRepo("# 注\n", async (root) => {
    deepStrictEqual(await loadDevItems(root, BUILTIN), []);
  });
});

await test("the public shape has no items", async () => {
  await inTemporaryRepo(null, async (root) => {
    deepStrictEqual(await loadDevItems(root, BUILTIN), []);
  });
});

await test("the items keep the order of the section", async () => {
  await inTemporaryRepo(
    "[items]\nyard\tpnpm --silent yard check\nvase\tuv run pytest\n",
    async (root) => {
      const items = await loadDevItems(root, BUILTIN);
      deepStrictEqual(
        items.map((item) => item.name),
        ["yard", "vase"],
      );
    },
  );
});

await test("the dev items follow the built-in items and show their command", () => {
  const builtin = checkItems("main");
  const dev: readonly DevItem[] = [
    { name: "yard", command: ["pnpm", "--silent", "yard", "check"] },
    { name: "vase", command: ["uv", "run", "pytest"] },
  ];
  const items = withDevItems(builtin, dev);
  deepStrictEqual(
    items.map((item) => item.name),
    [...BUILTIN, "yard", "vase"],
  );
  const yard = items.find((item) => item.name === "yard");
  if (yard === undefined) {
    throw new Error("the yard item is missing");
  }
  strictEqual(yard.what, "pnpm --silent yard check");
  deepStrictEqual(yard.task, {
    kind: "command",
    command: ["pnpm", "--silent", "yard", "check"],
  });
  strictEqual(yard.build, "skip");
  strictEqual(yard.skipReason, "");
});

await test("a dev item is skipped when no changed place names it and runs otherwise", async () => {
  const text = [
    "[check]",
    "items\tloop-tool/ yard",
    "[items]",
    "yard\tnode -e process.exit(0)",
  ].join("\n");
  await inTemporaryRepo(text, async (root) => {
    const places = [...PLACES, ...(await loadCheckPlaces(root))];
    const graph = smallGraph();
    const dev = await loadDevItems(root, BUILTIN);
    const fresh = (): ReturnType<typeof checkItems> => withDevItems(checkItems("main"), dev);
    const skip = "--changed: nothing from main touches this";

    const named = fresh();
    applyPlan(named, plan(["loop-tool/cli.ts"], [], graph, places), "main", 1, []);
    strictEqual(itemNamed(named, "yard")?.skipReason, "");

    const other = fresh();
    applyPlan(other, plan(["a/src/lib.rs"], [], graph, places), "main", 1, []);
    strictEqual(itemNamed(other, "yard")?.skipReason, skip);

    const everything = fresh();
    applyPlan(everything, plan(["somewhere/new.rs"], [], graph, places), "main", 1, []);
    strictEqual(itemNamed(everything, "yard")?.skipReason, "");
  });
});

await test("a change to the devrepo runs every dev item", async () => {
  const text = [
    "[check]",
    "items\tloop-tool/ yard",
    "[items]",
    "yard\tnode -e process.exit(0)",
    "vase\tnode -e process.exit(0)",
  ].join("\n");
  await inTemporaryRepo(text, async (root) => {
    const places = await loadPlaces(root);
    const items = withDevItems(checkItems("main"), await loadDevItems(root, BUILTIN));
    applyPlan(items, plan([DEVELOPMENT_MARK], [], smallGraph(), places), "main", 1, []);
    strictEqual(itemNamed(items, "yard")?.skipReason, "");
    strictEqual(itemNamed(items, "vase")?.skipReason, "");
    strictEqual(itemNamed(items, "refs")?.skipReason, "");
  });
});

await test("a dev item runs and passes", async (context) => {
  context.mock.method(console, "log", () => undefined);
  await inTemporaryRepo("[items]\nzero\tnode -e process.exit(0)\n", async (root) => {
    strictEqual(await run(root, ["--only", "zero"], "check"), 0);
  });
});

await test("a dev item that exits non-zero fails the check", async (context) => {
  const lines: string[] = [];
  context.mock.method(console, "log", (line?: string) => {
    lines.push(line ?? "");
  });
  await inTemporaryRepo("[items]\nboom\tnode -e process.exit(3)\n", async (root) => {
    strictEqual(await run(root, ["--only", "boom"], "check"), 1);
  });
  ok(
    lines.some((line) => /^boom\s+node -e process\.exit\(3\)\s+failed\s/u.test(line)),
    lines.join("\n"),
  );
  ok(
    lines.some((line) => line.startsWith("--- boom (")),
    lines.join("\n"),
  );
});
