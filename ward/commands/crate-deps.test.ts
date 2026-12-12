// `ward crate-deps` の読みと判定。外部のプロセスは起こさず、記録したJSONの見本を読む。
import { deepStrictEqual, ok, strictEqual } from "node:assert";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { ALLOWED, PURE_CRATES, SERDE_JSON_RESULT_FEATURES } from "../rules/allowed-crates.ts";
import { readMetadata } from "../lib/cargo-metadata.ts";
import {
  type Report,
  allowedPlaces,
  checkDependencies,
  checkJsonFeatures,
  checkNoStdSources,
  isWorkspaceDependency,
  stdCrateLines,
} from "./crate-deps.ts";

/** 記録したルートのワークスペース（`ward/fixtures/` の見本）。 */
const RECORDED_ROOT_A = await readFile(
  join(import.meta.dirname, "..", "fixtures", "recorded-root-a.json"),
  "utf8",
);

/** 記録の依存1つ。 */
interface DependencyRecord {
  readonly name: string;
  readonly source: string | null;
  readonly path: string | null;
  readonly rename: string | null;
  readonly kind: string | null;
  readonly target: string | null;
}

function dependency(
  name: string,
  source: string | null = null,
  path: string | null = null,
): DependencyRecord {
  return { name, source, path, rename: null, kind: null, target: null };
}

function dependencyWith(
  name: string,
  source: string | null,
  path: string | null,
  rename: string | null,
  target: string | null,
): DependencyRecord {
  return { name, source, path, rename, kind: null, target };
}

function packageAt(manifestDir: string, dependencies: readonly DependencyRecord[]): object {
  return {
    id: "member-id",
    name: "member",
    manifest_path: `${manifestDir}/Cargo.toml`,
    dependencies: [...dependencies],
  };
}

function metadataAt(workspaceRoot: string, packages: readonly object[]): unknown {
  return readMetadata(
    null,
    true,
    JSON.stringify({ workspace_members: ["member-id"], workspace_root: workspaceRoot, packages }),
    "",
  );
}

function workspace(packages: readonly object[]): unknown {
  return metadataAt("C:/work", packages);
}

function reportText(report: Report): string {
  return report.lines.join("\n");
}

function check(packages: readonly object[]): { readonly code: number; readonly out: string } {
  const report = checkDependencies(workspace(packages), "C:/work");
  return { code: report.code, out: reportText(report) };
}

function checkWorkspace(
  metadata: unknown,
  repository: string,
): { readonly code: number; readonly out: string } {
  const report = checkDependencies(metadata, repository);
  return { code: report.code, out: reportText(report) };
}

await test("each crate has one row in the allowed list", () => {
  const names = new Set(ALLOWED.map((entry) => entry.name));
  strictEqual(names.size, ALLOWED.length);
});

await test("the pure crates may use only the no std tables and raw may read json", () => {
  const allowed = allowedPlaces();
  const tables = ["hashbrown", "foldhash"];
  for (const name of tables) {
    const places = allowed.get(name);
    ok(places !== undefined, `the exception ${name} is in the list`);
    for (const pure of PURE_CRATES) {
      ok(places.has(pure), `${pure} may not use ${name}`);
    }
  }
  const json = ["serde", "serde_json"];
  for (const name of json) {
    const places = allowed.get(name);
    ok(places !== undefined, `the exception ${name} is in the list`);
    ok(places.has("raw"), `raw may not use ${name}`);
  }
  for (const pure of PURE_CRATES) {
    const readsJson = pure === "raw";
    for (const [name, places] of allowed) {
      if (tables.includes(name)) {
        continue;
      }
      if (json.includes(name)) {
        strictEqual(places.has(pure), readsJson, `${pure}: only raw may use ${name}`);
        continue;
      }
      strictEqual(places.has(pure), false, `${pure} may use ${name}`);
    }
  }
});

await test("a workspace path dependency is not counted and an outside path is", () => {
  const inside = dependency("cardsim-core", null, "C:/work/crates/core");
  const allowed = check([packageAt("C:/work/crates/member", [inside])]);
  strictEqual(allowed.code, 0, allowed.out);
  const outside = dependency("outside", null, "C:/other/crate");
  const rejected = check([packageAt("C:/work/crates/member", [outside])]);
  strictEqual(rejected.code, 1, rejected.out);
  ok(rejected.out.includes("may not use outside"), rejected.out);
});

await test("an external dependency must be allowed", () => {
  const rand = dependency("rand", "registry+https://x");
  const rejected = check([packageAt("C:/work/crates/member", [rand])]);
  strictEqual(rejected.code, 1, rejected.out);
  ok(rejected.out.includes("may not use rand"), rejected.out);
  ok(rejected.out.includes("crates/member/Cargo.toml"), rejected.out);
  // `raw` は `serde` を使ってよい。
  const serde = dependency("serde", "registry+https://x");
  const allowed = check([packageAt("C:/work/crates/raw", [serde])]);
  strictEqual(allowed.code, 0, allowed.out);
});

await test("a renamed dependency uses the package name", () => {
  // `name` は `package` の別名を解いた名前。`rename` はマニフェストのキー。
  const renamed = dependencyWith("rand", "registry+https://x", null, "cardsim-data", null);
  const rejected = check([packageAt("C:/work/crates/member", [renamed])]);
  strictEqual(rejected.code, 1, rejected.out);
  ok(rejected.out.includes("may not use rand"), rejected.out);
});

await test("dev and target dependencies are read", () => {
  const dev: DependencyRecord = { ...dependency("rand", "registry+https://x"), kind: "dev" };
  const devResult = check([packageAt("C:/work/crates/member", [dev])]);
  strictEqual(devResult.code, 1, devResult.out);
  const target = dependencyWith("rand", "registry+https://x", null, null, "cfg(windows)");
  const targetResult = check([packageAt("C:/work/crates/member", [target])]);
  strictEqual(targetResult.code, 1, targetResult.out);
});

await test("a path dependency from another workspace into the repository is not counted", () => {
  const metadata = metadataAt("C:/work/sub", [
    packageAt("C:/work/sub/tool", [dependency("cardsim-core", null, "C:/work/crates/core")]),
  ]);
  const result = checkWorkspace(metadata, "C:/work");
  strictEqual(result.code, 0, result.out);
  ok(result.out.includes("0 external in 1 crates"), result.out);
});

await test("an external dependency of another workspace must be allowed", () => {
  const dependencies = [
    dependency("rand", "registry+https://x"),
    dependency("outside", null, "C:/other/crate"),
  ];
  const metadata = metadataAt("C:/work/sub", [packageAt("C:/work/sub/tool", dependencies)]);
  const result = checkWorkspace(metadata, "C:/work");
  strictEqual(result.code, 1, result.out);
  ok(result.out.includes("sub/tool/Cargo.toml: tool may not use rand"), result.out);
  ok(result.out.includes("may not use outside"), result.out);
});

await test("an extern crate std line is a violation", () => {
  const text = "use core::fmt;\nextern crate std;\nfn f() {}\n";
  deepStrictEqual(stdCrateLines(text), [{ line: 2, code: "extern crate std;" }]);
  // 属性・可視性・コメントが同じ行にあっても見つける。
  for (const line of [
    "#[allow(unused_extern_crates)] extern crate std;",
    "pub extern crate std;",
    "extern crate /* probe */ std;",
    "extern crate std as sys;",
  ]) {
    deepStrictEqual(stdCrateLines(line), [{ line: 1, code: line }]);
  }
  // コメントと文字列の中はコードではない。
  const comments =
    '// extern crate std;\n/*\nextern crate std;\n*/\nconst S: &str = "extern crate std;";\n';
  deepStrictEqual(stdCrateLines(comments), []);
  deepStrictEqual(stdCrateLines("use core::hash::Hash;\n"), []);
});

await test("the no std check reads the sources of the pure crates", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-crate-deps-"));
  try {
    await mkdir(join(root, "crates", "core", "src"), { recursive: true });
    await writeFile(
      join(root, "crates", "core", "src", "lib.rs"),
      "use core::fmt;\nextern crate std;\n",
    );
    const report = await checkNoStdSources(root);
    strictEqual(report.code, 1, reportText(report));
    strictEqual(report.lines.length, 1, reportText(report));
    const line = report.lines[0] ?? "";
    ok(line.startsWith("crates/core/src/lib.rs:2: "), reportText(report));
    ok(line.includes("extern crate std;"), reportText(report));
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

await test("a path inside the repository is a workspace dependency", () => {
  ok(isWorkspaceDependency(null, "C:/work/crates/core", "C:/work"));
  strictEqual(isWorkspaceDependency("registry+https://x", null, "C:/work"), false);
  strictEqual(isWorkspaceDependency(null, "C:/other/crate", "C:/work"), false);
});

/** `cargo metadata` の `resolve` の見本。`serde_json` と、ほかの crate（`indexmap`）のノードを持つ。 */
function resolvedMetadata(
  serdeJsonFeatures: readonly string[],
  otherFeatures: readonly string[],
): unknown {
  return readMetadata(
    null,
    true,
    JSON.stringify({
      packages: [
        {
          id: "registry+https://github.com/rust-lang/crates.io-index#serde_json@1.0.154",
          name: "serde_json",
        },
        {
          id: "registry+https://github.com/rust-lang/crates.io-index#indexmap@2.0.0",
          name: "indexmap",
        },
      ],
      resolve: {
        nodes: [
          {
            id: "registry+https://github.com/rust-lang/crates.io-index#serde_json@1.0.154",
            features: [...serdeJsonFeatures],
          },
          {
            id: "registry+https://github.com/rust-lang/crates.io-index#indexmap@2.0.0",
            features: [...otherFeatures],
          },
        ],
      },
    }),
    "",
  );
}

await test("a feature that changes the raw result fails", () => {
  for (const feature of SERDE_JSON_RESULT_FEATURES) {
    const report = checkJsonFeatures(resolvedMetadata(["default", "std", feature], ["std"]));
    strictEqual(report.code, 1, `${feature}: ${reportText(report)}`);
    ok(reportText(report).includes(feature), `${feature}: ${reportText(report)}`);
  }
});

await test("the default serde json features pass", () => {
  const report = checkJsonFeatures(
    resolvedMetadata(
      ["default", "std", "alloc", "preserve_order", "raw_value", "unbounded_depth"],
      ["std", "arbitrary_precision"],
    ),
  );
  strictEqual(report.code, 0, reportText(report));
  ok(reportText(report).includes("none of"), reportText(report));
});

await test("the recorded root workspace passes", async () => {
  const root = await mkdtemp(join(tmpdir(), "ward-crate-deps-"));
  try {
    const metadata = readMetadata(null, true, RECORDED_ROOT_A, "");
    const noStd = await checkNoStdSources(root);
    const dependencies = checkDependencies(metadata, "C:\\w");
    strictEqual(noStd.code, 0, reportText(noStd));
    strictEqual(dependencies.code, 0, reportText(dependencies));
    ok(reportText(noStd).includes("no `extern crate std` in 15 crates"), reportText(noStd));
    ok(reportText(dependencies).includes("0 external in 1 crates"), reportText(dependencies));
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
