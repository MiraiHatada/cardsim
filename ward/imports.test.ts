// パッケージの間の import の検査。
//
// `ward` はほかのパッケージを import しない（パッケージ名でも相対のパスでも）。
// ほかのパッケージが `ward` をパッケージ名で import してよいのは、`ward/rules/package-imports.ts` の表にあって依存を宣言したときだけ。
// ほかのパッケージどうしは import せず、相対のパスでほかのパッケージのディレクトリを指してもならない。
// ほかのパッケージとその名前は、ルート直下の各ディレクトリの `package.json` から読む（このファイルにほかのパッケージの名前を書かない）。
// oxlint の `no-restricted-imports` は文字列のリテラルの指定子しか見ないので、動的な import は、ソースの本文から `import` の直後の丸括弧を探して丸ごと禁じる。
// コメントや文字列に書いても落ちるので、その形を文に書かない。
import { deepStrictEqual } from "node:assert";
import { readdir, readFile } from "node:fs/promises";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { test } from "node:test";

import { isRecord, parseJson } from "./lib/json.ts";
import { ALLOWED_IMPORTS, type AllowedImport } from "./rules/package-imports.ts";

/** import の検査が見るパッケージ。 */
interface PackageSource {
  /** リポジトリのルートからのディレクトリ。 */
  readonly dir: string;
  readonly name: string;
  /** `package.json` が宣言している依存の名前。 */
  readonly dependencies: ReadonlySet<string>;
  /** ディレクトリからの相対パスと、ソースの本文。 */
  readonly files: ReadonlyMap<string, string>;
}

// `import` と丸括弧の間の空白とコメント（`/* */` と行の `//`）も読み飛ばす。
const DYNAMIC_IMPORT = /\bimport(?:\s|\/\*[\s\S]*?\*\/|\/\/[^\n]*\n)*\(/u;
/** 静的な import の指定子。 */
const STATIC_IMPORT = /\bfrom\s*"([^"]+)"|\bimport\s*"([^"]+)"/gu;

/** ソースの本文の、静的な import の指定子。 */
export function importSpecifiers(source: string): readonly string[] {
  const specifiers: string[] = [];
  for (const match of source.matchAll(STATIC_IMPORT)) {
    const specifier = match[1] ?? match[2];
    if (specifier !== undefined) {
      specifiers.push(specifier);
    }
  }
  return specifiers;
}

/** `fromDir` からの相対の指定子が、パッケージの外を指すか。 */
function leaves(dir: string, fromDir: string, specifier: string): boolean {
  const resolved = isAbsolute(specifier) ? specifier : resolve(fromDir, specifier);
  const path = relative(dir, resolved);
  return path === ".." || path.startsWith(`..${sep}`) || isAbsolute(path);
}

/** `specifier` がパッケージ `name` を指すか（サブパスを含む）。 */
function namesPackage(specifier: string, name: string): boolean {
  return specifier === name || specifier.startsWith(`${name}/`);
}

/** `path` がディレクトリ `dir` の中か。ディレクトリそのものも「中」と数える（`relative` が空になる）。 */
function inside(dir: string, path: string): boolean {
  const found = relative(dir, path);
  return found !== ".." && !found.startsWith(`..${sep}`) && !isAbsolute(found);
}

/** `root` をリポジトリのルートとするときの、import の違反。 */
export function importViolations(
  root: string,
  ward: PackageSource,
  siblings: readonly PackageSource[],
  allowed: readonly AllowedImport[] = ALLOWED_IMPORTS,
): readonly string[] {
  const violations: string[] = [];
  const wardDir = resolve(root, ward.dir);
  const siblingNames = new Set(siblings.map((sibling) => sibling.name));
  for (const [path, source] of ward.files) {
    for (const specifier of importSpecifiers(source)) {
      if (specifier.startsWith(".")) {
        if (leaves(wardDir, resolve(wardDir, dirname(path)), specifier)) {
          violations.push(`${ward.dir}/${path}: imports ${specifier} outside the package`);
        }
        continue;
      }
      if (specifier === ward.name || specifier.startsWith(`${ward.name}/`)) {
        continue;
      }
      for (const name of siblingNames) {
        if (namesPackage(specifier, name)) {
          violations.push(`${ward.dir}/${path}: imports ${specifier}`);
        }
      }
    }
  }
  for (const sibling of siblings) {
    const siblingDir = resolve(root, sibling.dir);
    for (const [path, source] of sibling.files) {
      for (const specifier of importSpecifiers(source)) {
        if (specifier.startsWith(".")) {
          const resolved = resolve(siblingDir, dirname(path), specifier);
          // ほかのパッケージへ相対のパスで入ってはならない。
          for (const other of [ward, ...siblings]) {
            if (other.dir === sibling.dir) {
              continue;
            }
            if (inside(resolve(root, other.dir), resolved)) {
              violations.push(`${sibling.dir}/${path}: imports ${specifier} by a relative path`);
              break;
            }
          }
          continue;
        }
        if (namesPackage(specifier, sibling.name)) {
          continue;
        }
        // `ward` は、この表が許した向きのパッケージだけが import してよい。
        if (namesPackage(specifier, ward.name)) {
          const direction = allowed.some((entry) => entry.from === sibling.dir);
          if (!direction) {
            violations.push(
              `${sibling.dir}/${path}: imports ${specifier} from a disallowed package`,
            );
          } else if (!sibling.dependencies.has(ward.name)) {
            violations.push(
              `${sibling.dir}/${path}: imports ${specifier} without depending on ${ward.name}`,
            );
          }
          continue;
        }
        // ほかのパッケージ（`ward` 以外）は、依存として宣言していても import してはならない。
        for (const name of siblingNames) {
          if (namesPackage(specifier, name)) {
            violations.push(`${sibling.dir}/${path}: imports ${specifier}`);
            break;
          }
        }
      }
    }
  }
  return violations;
}

/** パッケージのディレクトリの `.ts` のファイル（`node_modules` を除く）。 */
async function sourceFiles(dir: string): Promise<ReadonlyMap<string, string>> {
  const found = new Map<string, string>();
  const entries = await readdir(dir, { recursive: true });
  for (const entry of entries.toSorted()) {
    if (!entry.endsWith(".ts") || entry.includes("node_modules")) {
      continue;
    }
    const path = join(dir, entry);
    found.set(entry.replace(/\\/gu, "/"), await readFile(path, "utf8"));
  }
  return found;
}

/** リポジトリのルートにある、`ward` 以外のパッケージ。 */
async function siblingPackages(root: string): Promise<readonly PackageSource[]> {
  const found: PackageSource[] = [];
  for (const entry of await readdir(root, { withFileTypes: true })) {
    if (!entry.isDirectory() || entry.name.startsWith(".") || entry.name === "node_modules") {
      continue;
    }
    if (entry.name === "ward" || entry.name === "target") {
      continue;
    }
    let text: string;
    try {
      text = await readFile(join(root, entry.name, "package.json"), "utf8");
    } catch {
      continue;
    }
    const value = parseJson(text, join(entry.name, "package.json"));
    if (!isRecord(value)) {
      continue;
    }
    const name = value["name"];
    if (typeof name !== "string") {
      continue;
    }
    const dependencies = new Set<string>();
    for (const section of ["dependencies", "devDependencies", "optionalDependencies"]) {
      const declared = value[section];
      if (isRecord(declared)) {
        for (const dependency of Object.keys(declared)) {
          dependencies.add(dependency);
        }
      }
    }
    found.push({
      dir: entry.name,
      name,
      dependencies,
      files: await sourceFiles(join(root, entry.name)),
    });
  }
  return found;
}

/** 本文に動的な import を含むファイル。 */
function filesWithDynamicImport(sources: ReadonlyMap<string, string>): readonly string[] {
  return [...sources].filter(([, text]) => DYNAMIC_IMPORT.test(text)).map(([path]) => path);
}

const root = resolve(import.meta.dirname, "..");
const ward: PackageSource = {
  dir: "ward",
  name: "cardsim-ward",
  dependencies: new Set(),
  files: await sourceFiles(import.meta.dirname),
};
const siblings = await siblingPackages(root);

await test("the imports between the packages follow the allowed directions", () => {
  deepStrictEqual(importViolations(root, ward, siblings), []);
});

await test("the sources of every package contain no dynamic import", () => {
  const packages = [ward, ...siblings];
  for (const pkg of packages) {
    deepStrictEqual(filesWithDynamicImport(pkg.files), [], pkg.dir);
  }
});

await test("a dynamic import with a template specifier is found", () => {
  // 探す形をこのファイルの本文に書かないよう、丸括弧を文字の番号から作る。
  const open = String.fromCharCode(40);
  const tick = "`";
  const sources = new Map([
    ["template.ts", `const ts = await import${open}${tick}typescript${tick});\n`],
    ["spaced.ts", `const fs = await import ${open}"node:fs");\n`],
    ["block-comment.ts", `const ts = await import/**/${open}${tick}typescript${tick});\n`],
    ["line-comment.ts", `const ts = await import // x\n${open}${tick}typescript${tick});\n`],
    ["static.ts", 'import { join } from "node:path";\n'],
  ]);
  deepStrictEqual(filesWithDynamicImport(sources), [
    "template.ts",
    "spaced.ts",
    "block-comment.ts",
    "line-comment.ts",
  ]);
});

/** 例の import の行。このファイル自身を検査が読んでも例に当たらないよう、指定子は組み立てる。 */
function importLine(specifier: string): string {
  return `import { x } from ${JSON.stringify(specifier)};\n`;
}

await test("ward importing a sibling by its package name is a violation", () => {
  const violations = importViolations(
    process.cwd(),
    {
      dir: "ward",
      name: "cardsim-ward",
      dependencies: new Set(),
      files: new Map([["a.ts", importLine("cardsim-other/lib/x.ts")]]),
    },
    [{ dir: "other", name: "cardsim-other", dependencies: new Set(), files: new Map() }],
  );
  deepStrictEqual(violations, ["ward/a.ts: imports cardsim-other/lib/x.ts"]);
});

await test("ward importing a sibling by a relative path is a violation", () => {
  const violations = importViolations(
    process.cwd(),
    {
      dir: "ward",
      name: "cardsim-ward",
      dependencies: new Set(),
      files: new Map([["a.ts", importLine("../other/lib/x.ts")]]),
    },
    [{ dir: "other", name: "cardsim-other", dependencies: new Set(), files: new Map() }],
  );
  deepStrictEqual(violations, ["ward/a.ts: imports ../other/lib/x.ts outside the package"]);
});

await test("a sibling importing ward by a relative path is a violation", () => {
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(["cardsim-ward"]),
        files: new Map([["a.ts", importLine("../ward/lib/json.ts")]]),
      },
    ],
  );
  deepStrictEqual(violations, ["other/a.ts: imports ../ward/lib/json.ts by a relative path"]);
});

await test("a sibling importing another sibling by a relative path is a violation", () => {
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(),
        files: new Map([["a.ts", importLine("../third/lib/x.ts")]]),
      },
      { dir: "third", name: "cardsim-third", dependencies: new Set(), files: new Map() },
    ],
  );
  deepStrictEqual(violations, ["other/a.ts: imports ../third/lib/x.ts by a relative path"]);
});

await test("a sibling importing a package directory by a relative path is a violation", () => {
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(),
        files: new Map([
          ["a.ts", importLine("../ward")],
          ["b.ts", importLine("../ward/")],
          ["c.ts", importLine("../third")],
          ["d.ts", importLine("../ward/main.ts")],
        ]),
      },
      { dir: "third", name: "cardsim-third", dependencies: new Set(), files: new Map() },
    ],
  );
  deepStrictEqual(violations, [
    "other/a.ts: imports ../ward by a relative path",
    "other/b.ts: imports ../ward/ by a relative path",
    "other/c.ts: imports ../third by a relative path",
    "other/d.ts: imports ../ward/main.ts by a relative path",
  ]);
});

await test("a sibling importing ward is allowed when the direction and the dependency agree", () => {
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(["cardsim-ward"]),
        files: new Map([["a.ts", importLine("cardsim-ward/lib/json.ts")]]),
      },
    ],
    [{ from: "other", reason: "test" }],
  );
  deepStrictEqual(violations, []);
});

await test("a dependency declaration alone does not allow the import", () => {
  // 違反の例：`ward` を依存として宣言して import しても、表に無いパッケージには許さない。
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(["cardsim-ward"]),
        files: new Map([["a.ts", importLine("cardsim-ward/lib/json.ts")]]),
      },
    ],
  );
  deepStrictEqual(violations, [
    "other/a.ts: imports cardsim-ward/lib/json.ts from a disallowed package",
  ]);
});

await test("a sibling importing ward without depending on it is a violation", () => {
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(),
        files: new Map([["a.ts", importLine("cardsim-ward/lib/json.ts")]]),
      },
    ],
    [{ from: "other", reason: "test" }],
  );
  deepStrictEqual(violations, [
    "other/a.ts: imports cardsim-ward/lib/json.ts without depending on cardsim-ward",
  ]);
});

await test("a sibling importing another sibling by its package name is a violation", () => {
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(),
        files: new Map([["a.ts", importLine("cardsim-third/lib/pnpm.ts")]]),
      },
      { dir: "third", name: "cardsim-third", dependencies: new Set(), files: new Map() },
    ],
  );
  deepStrictEqual(violations, ["other/a.ts: imports cardsim-third/lib/pnpm.ts"]);
});

await test("a sibling importing itself by its package name is allowed", () => {
  const violations = importViolations(
    process.cwd(),
    { dir: "ward", name: "cardsim-ward", dependencies: new Set(), files: new Map() },
    [
      {
        dir: "other",
        name: "cardsim-other",
        dependencies: new Set(),
        files: new Map([["a.ts", importLine("cardsim-other/lib/x.ts")]]),
      },
    ],
  );
  deepStrictEqual(violations, []);
});

await test("node modules and the files of the package itself are allowed", () => {
  const violations = importViolations(
    process.cwd(),
    {
      dir: "ward",
      name: "cardsim-ward",
      dependencies: new Set(),
      files: new Map([
        ["a.ts", 'import { join } from "node:path";\nimport { b } from "./b.ts";\n'],
        ["b.ts", "export const b = 1;\n"],
      ]),
    },
    [],
  );
  deepStrictEqual(violations, []);
});

await test("every package source is read", () => {
  deepStrictEqual(ward.files.size > 0, true);
  for (const sibling of siblings) {
    deepStrictEqual(sibling.files.size > 0, true, sibling.dir);
  }
});
