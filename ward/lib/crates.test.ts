// `ward crate-graph` の crate の表と図。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { test } from "node:test";

import { type CrateInfo, type Dep, crateInfo, depLabel, diagram, table } from "./crates.ts";
import { type Row, productRow, screenRow, toolRow } from "../rules/layers.ts";

function dep(name: string, kinds: readonly string[]): Dep {
  return { name, alias: null, kinds: [...kinds].toSorted() };
}

function sample(): CrateInfo[] {
  return [
    {
      name: "cardsim-a",
      dir: "crates/a",
      kind: "lib+bin",
      bins: ["a"],
      examples: [],
      deps: [dep("cardsim-b", ["normal", "dev"])],
    },
    {
      name: "cardsim-b",
      dir: "crates/b",
      kind: "lib",
      bins: [],
      examples: [],
      deps: [],
    },
  ];
}

/** 依存だけを持つライブラリの crate。 */
function crate(name: string, deps: readonly Dep[]): CrateInfo {
  return { name, dir: `crates/${name}`, kind: "lib", bins: [], examples: [], deps };
}

function sampleTable(): readonly Row[] {
  return [
    productRow("cardsim-a", "material", "shell"),
    productRow("cardsim-b", "foundation", "pure"),
  ];
}

await test("dev only dependencies come last", () => {
  const packageValue = {
    name: "cardsim-x",
    targets: [{ kind: ["lib"], name: "cardsim_x" }],
    dependencies: [
      { name: "cardsim-a", rename: null, kind: "dev" },
      { name: "cardsim-b", rename: null, kind: "build" },
      { name: "cardsim-c", rename: null, kind: null },
      { name: "cardsim-d", rename: null, kind: "dev" },
      { name: "cardsim-d", rename: null, kind: null },
      { name: "cardsim-e", rename: null, kind: null },
    ],
  };
  const members = new Set(["cardsim-a", "cardsim-b", "cardsim-c", "cardsim-d", "cardsim-e"]);
  const info = crateInfo(packageValue, "crates/x", members);
  deepStrictEqual(
    info.deps.map((dependency) => depLabel(dependency)),
    ["cardsim-c", "cardsim-d(dev+normal)", "cardsim-e", "cardsim-a(dev)", "cardsim-b(build)"],
  );
});

await test("the table has the layer the nature and the dependency marks", () => {
  deepStrictEqual(
    table(sample(), sampleTable()),
    [
      "| ディレクトリ | 区分 | 性質 | 種類 | bin | examples | 直接の内部依存（`dev`・`build` は印） |",
      "| --- | --- | --- | --- | --- | --- | --- |",
      "| `crates/a` | 素材 | shell | lib+bin | `a` | — | cardsim-b(dev+normal) |",
      "| `crates/b` | 土台 | 純粋 | lib | — | — | — |",
      "",
    ].join("\n"),
  );
});

await test("the product diagram puts the layers from top to bottom", () => {
  const crates = sample();
  crates.push({
    name: "cardsim-c",
    dir: "crates/c",
    kind: "lib",
    bins: [],
    examples: [],
    deps: [dep("cardsim-b", ["normal"])],
  });
  const layers = [
    productRow("cardsim-c", "service", "pure"),
    productRow("cardsim-a", "material", "shell"),
    productRow("cardsim-b", "value", "pure"),
  ];
  deepStrictEqual(
    diagram(crates, layers, "product"),
    [
      "graph TD",
      '    subgraph service["サービス"]',
      "        c",
      "    end",
      '    subgraph material["素材"]',
      "        a",
      "    end",
      '    subgraph value["値"]',
      "        b",
      "    end",
      "    service ~~~ material",
      "    material ~~~ value",
      "    c --> b",
      "    a --> b",
      "    classDef shell fill:#f3e3c8,color:#000",
      "    classDef threaded fill:#dcd3ef,color:#000",
      "    classDef pure fill:#d6e8f5,color:#000",
      "    class a shell",
      "    class c,b pure",
      "",
    ].join("\n"),
  );
});

await test("the product diagram draws edges that another path reaches as gray dashes", () => {
  const crates: CrateInfo[] = [
    {
      name: "cardsim-a",
      dir: "crates/a",
      kind: "lib",
      bins: [],
      examples: [],
      deps: [dep("cardsim-b", ["normal"]), dep("cardsim-c", ["normal"])],
    },
    {
      name: "cardsim-b",
      dir: "crates/b",
      kind: "lib",
      bins: [],
      examples: [],
      deps: [dep("cardsim-c", ["normal"])],
    },
    { name: "cardsim-c", dir: "crates/c", kind: "lib", bins: [], examples: [], deps: [] },
  ];
  const layers = [
    productRow("cardsim-a", "service", "pure"),
    productRow("cardsim-b", "combination", "pure"),
    productRow("cardsim-c", "material", "pure"),
  ];
  const picture = diagram(crates, layers, "product");
  ok(picture !== null);
  // 見えない線2本（0・1）、骨組み2本（2・3）の次の4番が灰色の破線。a→cはbを通っても届く。
  ok(
    picture.includes(
      [
        "    a --> b",
        "    b --> c",
        "    a -.-> c",
        "    linkStyle 4 stroke:#999,stroke-width:1px",
        "",
      ].join("\n"),
    ),
    picture,
  );
});

await test("the product diagram draws no edge into the foundation", () => {
  const crates = [
    infoWith("cardsim-a", ["cardsim-b", "cardsim-c"]),
    infoWith("cardsim-b", ["cardsim-c"]),
    infoWith("cardsim-c", []),
  ];
  const layers = [
    productRow("cardsim-a", "service", "pure"),
    productRow("cardsim-b", "material", "pure"),
    productRow("cardsim-c", "foundation", "pure"),
  ];
  const picture = diagram(crates, layers, "product");
  ok(picture !== null);
  ok(picture.includes("    a --> b\n"), picture);
  ok(!picture.includes("b --> c"), picture);
  ok(!picture.includes("a -.-> c"), picture);
  ok(picture.includes("土台（どこからでも読める。矢印は描かない）"), picture);
  ok(!picture.includes("linkStyle"), picture);
});

function infoWith(name: string, normal: readonly string[]): CrateInfo {
  return {
    name,
    dir: `crates/${name.startsWith("cardsim-") ? name.slice("cardsim-".length) : name}`,
    kind: "lib",
    bins: [],
    examples: [],
    deps: normal.map((depName) => dep(depName, ["normal"])),
  };
}

await test("the product diagram draws only normal dependencies", () => {
  const crates = sample();
  const first = crates[0];
  ok(first !== undefined);
  crates[0] = { ...first, deps: [dep("cardsim-b", ["dev"])] };
  const picture = diagram(crates, sampleTable(), "product");
  ok(picture !== null);
  ok(!picture.includes("-->"), picture);
  ok(!picture.includes("-.->"), picture);
});

await test("the tool diagram puts the tools in one subgraph and dashes dev only edges", () => {
  const crates: CrateInfo[] = [
    { name: "cardsim-a", dir: "crates/a", kind: "lib", bins: [], examples: [], deps: [] },
    { name: "cardsim-b", dir: "crates/b", kind: "lib", bins: [], examples: [], deps: [] },
    {
      name: "cardsim-testcards",
      dir: "crates/testcards",
      kind: "bin",
      bins: ["cardsim-testcards"],
      examples: [],
      deps: [dep("cardsim-a", ["normal"])],
    },
    {
      name: "cardsim-mock-site",
      dir: "crates/mock-site",
      kind: "lib+bin",
      bins: ["cardsim-mock-site"],
      examples: [],
      deps: [dep("cardsim-b", ["dev"])],
    },
  ];
  const layers = [
    productRow("cardsim-a", "material", "pure"),
    productRow("cardsim-b", "foundation", "pure"),
    toolRow("cardsim-testcards", "shell"),
    toolRow("cardsim-mock-site", "shell"),
  ];
  deepStrictEqual(
    diagram(crates, layers, "tool"),
    [
      "graph TD",
      '    subgraph tool["道具"]',
      "        testcards",
      "        mock-site",
      "    end",
      "    testcards --> a",
      "    mock-site -.-> b",
      "",
    ].join("\n"),
  );
});

await test("the screens are one box in the product and have their own diagram", () => {
  const app = dep("cardsim-app", ["normal"]);
  const crates = [
    crate("cardsim-app", []),
    crate("cardsim-gui", [app, dep("cardsim-gui-parts", ["normal"])]),
    crate("cardsim-gui-parts", [app]),
  ];
  const layers = [
    screenRow("cardsim-gui", "entry"),
    screenRow("cardsim-gui-parts", "parts"),
    productRow("cardsim-app", "interface", "shell"),
  ];
  const product = diagram(crates, layers, "product") ?? "";
  ok(product.includes("    gui --> app\n"));
  ok(!product.includes("gui-parts"));
  deepStrictEqual(
    diagram(crates, layers, "screens"),
    [
      "graph TD",
      '    subgraph entry["入口"]',
      "        gui",
      "    end",
      '    subgraph parts["部品"]',
      "        gui-parts",
      "    end",
      "    gui --> gui-parts",
      "",
    ].join("\n"),
  );
});

await test("a group without crates has no diagram", () => {
  strictEqual(diagram(sample(), sampleTable(), "tool"), null);
  strictEqual(diagram(sample(), sampleTable(), "screens"), null);
});

await test("the kind comes from the targets", () => {
  const packageValue = {
    name: "p",
    targets: [
      { name: "p", kind: ["lib"] },
      { name: "p", kind: ["bin"] },
      { name: "p", kind: ["example"] },
    ],
    dependencies: [],
  };
  const info = crateInfo(packageValue, "crates/p", new Set());
  strictEqual(info.kind, "lib+bin");
  deepStrictEqual(info.bins, ["p"]);
  deepStrictEqual(info.examples, ["p"]);
});

await test("a renamed dependency shows the key and the package name", () => {
  const renamed: Dep = { name: "cardsim-data", alias: "data", kinds: ["normal"] };
  strictEqual(depLabel(renamed), "data→cardsim-data");
  const renamedDev: Dep = { name: "cardsim-data", alias: "data", kinds: ["dev"] };
  strictEqual(depLabel(renamedDev), "data→cardsim-data(dev)");
});
