// `pnpm ward npm-deps`：直接の依存と、間接を含むすべての依存のライセンスを確かめる。
import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";

import { ALLOWED_DEPENDENCIES, type AllowedDependency } from "../rules/allowed-dependencies.ts";
import { startCommand } from "../lib/arguments.ts";
import { isDirectory } from "../lib/fs.ts";
import { describeError, isRecord, parseJson } from "../lib/json.ts";

/** `package.json` に書かれた直接の依存1つ。 */
export interface DirectDependency {
  readonly name: string;
  readonly version: string;
  /** `dependencies`・`devDependencies`・`optionalDependencies` のどれか。 */
  readonly place: string;
}

/** `node_modules` に入っているパッケージ1つ。 */
export interface InstalledPackage {
  readonly name: string;
  readonly version: string;
  readonly license: string | null;
}

/** 版が固定で書かれている形（`^`・`~`・範囲を使わない）。 */
const PINNED_VERSION = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

/** 依存に許すライセンス。決まりの「外部のクレート」と同じ集合。 */
const ALLOWED_LICENSES: ReadonlySet<string> = new Set([
  "MIT",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "ISC",
  "Zlib",
  "0BSD",
  "CC0-1.0",
  "Unicode-3.0",
  "BSL-1.0",
  "CDLA-Permissive-2.0",
  "Unlicense",
  "blessing",
  // 改変しない依存としてだけ許す。
  "MPL-2.0",
]);

/** `package.json` のテキストから、直接の依存を読む。`where` は誤りに添えるファイルの名前。 */
export function directDependenciesText(
  text: string,
  where = "package.json",
): readonly DirectDependency[] {
  const value = parseJson(text, where);
  if (!isRecord(value)) {
    throw new Error(`${where}: the root is not an object`);
  }
  const dependencies: DirectDependency[] = [];
  for (const place of ["dependencies", "devDependencies", "optionalDependencies"]) {
    const section = value[place];
    if (section === undefined) {
      continue;
    }
    if (!isRecord(section)) {
      throw new Error(`${where}: ${place} is not an object`);
    }
    for (const [name, version] of Object.entries(section)) {
      if (typeof version !== "string") {
        throw new Error(`${where}: ${place}.${name} is not a string`);
      }
      dependencies.push({ name, version, place });
    }
  }
  return dependencies;
}

/** 直接の依存が、許可の一覧にあり、版が固定で書かれているか。違反を1行ずつ返す。 */
export function directDependencyFailures(
  dependencies: readonly DirectDependency[],
  allowed: readonly AllowedDependency[],
  where = "package.json",
  directory?: string,
): readonly string[] {
  const entries = new Map(allowed.map((entry) => [entry.name, entry]));
  const at = directory?.replace(/\\/gu, "/");
  const failures: string[] = [];
  for (const dependency of dependencies) {
    // ワークスペースのパッケージはこのリポジトリの中のコードで、外部の依存ではないので、許可の一覧と照らさない。
    if (dependency.version.startsWith("workspace:")) {
      continue;
    }
    const entry = entries.get(dependency.name);
    if (entry === undefined) {
      failures.push(
        `${where}: ${dependency.place}.${dependency.name} is not in the allowed list (ward/rules/allowed-dependencies.ts; add a dependency only with the user's agreement)`,
      );
    } else if (
      entry.directories !== undefined &&
      at !== undefined &&
      !entry.directories.includes(at)
    ) {
      failures.push(
        `${where}: ${dependency.place}.${dependency.name} is only allowed in ${entry.directories.join(", ")} (not in ${at})`,
      );
    }
    if (!PINNED_VERSION.test(dependency.version)) {
      failures.push(
        `${where}: ${dependency.place}.${dependency.name} is ${dependency.version}; write the exact version without ^ or ~`,
      );
    }
  }
  return failures;
}

/** ライセンスの式を読み、許すライセンスだけで満たせるか。`OR` はどれか、`AND` はすべて。 */
export function licenseAllowed(expression: string): boolean {
  const tokens = licenseTokens(expression);
  if (tokens.length === 0) {
    return false;
  }
  const cursor = { index: 0 };
  const value = parseLicenseOr(tokens, cursor);
  return cursor.index === tokens.length && value;
}

/** ライセンスの式を、括弧と `AND`・`OR` と、それ以外の語に分ける。 */
function licenseTokens(expression: string): readonly string[] {
  const tokens: string[] = [];
  let word = "";
  const flush = () => {
    if (word !== "") {
      tokens.push(word);
      word = "";
    }
  };
  for (const char of expression) {
    if (char === "(" || char === ")") {
      flush();
      tokens.push(char);
    } else if (char === " ") {
      flush();
    } else {
      word += char;
    }
  }
  flush();
  return tokens;
}

interface Cursor {
  index: number;
}

function parseLicenseOr(tokens: readonly string[], cursor: Cursor): boolean {
  let value = parseLicenseAnd(tokens, cursor);
  while (tokens[cursor.index] === "OR") {
    cursor.index += 1;
    const right = parseLicenseAnd(tokens, cursor);
    value = value || right;
  }
  return value;
}

function parseLicenseAnd(tokens: readonly string[], cursor: Cursor): boolean {
  let value = parseLicenseAtom(tokens, cursor);
  while (tokens[cursor.index] === "AND") {
    cursor.index += 1;
    const right = parseLicenseAtom(tokens, cursor);
    value = value && right;
  }
  return value;
}

function parseLicenseAtom(tokens: readonly string[], cursor: Cursor): boolean {
  if (tokens[cursor.index] === "(") {
    cursor.index += 1;
    const value = parseLicenseOr(tokens, cursor);
    if (tokens[cursor.index] === ")") {
      cursor.index += 1;
    }
    return value;
  }
  const words: string[] = [];
  for (;;) {
    const token = tokens[cursor.index];
    if (
      token === undefined ||
      token === "AND" ||
      token === "OR" ||
      token === "(" ||
      token === ")"
    ) {
      break;
    }
    words.push(token);
    cursor.index += 1;
  }
  if (words.length === 0) {
    return false;
  }
  // `Apache-2.0 WITH LLVM-exception` のような例外つきの式は、1語としてまとめて照らす。
  return ALLOWED_LICENSES.has(words.join(" "));
}

/** 依存のライセンスが許す集合の外なら、1行ずつ返す。 */
export function licenseFailures(packages: readonly InstalledPackage[]): readonly string[] {
  const failures: string[] = [];
  for (const pkg of packages) {
    if (pkg.license === null) {
      failures.push(`${pkg.name}@${pkg.version}: no license`);
    } else if (!licenseAllowed(pkg.license)) {
      failures.push(
        `${pkg.name}@${pkg.version}: license ${pkg.license} is outside the allowed set`,
      );
    }
  }
  return failures;
}

/** ライセンスごとのパッケージの数。 */
export function licenseBreakdown(
  packages: readonly InstalledPackage[],
): readonly { readonly license: string; readonly count: number }[] {
  const counts = new Map<string, number>();
  for (const pkg of packages) {
    const license = pkg.license ?? "(none)";
    counts.set(license, (counts.get(license) ?? 0) + 1);
  }
  return [...counts.entries()]
    .map(([license, count]) => ({ license, count }))
    .toSorted((left, right) => left.license.localeCompare(right.license));
}

/** `node_modules` の中の、間接を含むすべてのパッケージ。 */
export async function installedPackages(nodeModules: string): Promise<readonly InstalledPackage[]> {
  const pnpm = join(nodeModules, ".pnpm");
  const found = new Map<string, InstalledPackage>();
  for (const entry of await readdir(pnpm)) {
    // `.pnpm/node_modules` は、ほかの場所へのリンクを並べた所。実体は各パッケージの下にある。
    if (entry === "node_modules") {
      continue;
    }
    const modules = join(pnpm, entry, "node_modules");
    if (!(await isDirectory(modules))) {
      continue;
    }
    for (const name of await readdir(modules)) {
      const directories = name.startsWith("@")
        ? (await readdir(join(modules, name))).map((child) => join(modules, name, child))
        : [join(modules, name)];
      for (const directory of directories) {
        const pkg = await readInstalledPackage(join(directory, "package.json"));
        if (pkg !== undefined) {
          found.set(`${pkg.name}@${pkg.version}`, pkg);
        }
      }
    }
  }
  return [...found.values()].toSorted((left, right) =>
    `${left.name}@${left.version}`.localeCompare(`${right.name}@${right.version}`),
  );
}

async function readInstalledPackage(manifest: string): Promise<InstalledPackage | undefined> {
  let text: string;
  try {
    text = await readFile(manifest, "utf8");
  } catch {
    return undefined;
  }
  const value = parseJson(text, manifest);
  if (!isRecord(value)) {
    throw new Error(`${manifest}: the root is not an object`);
  }
  const name = value["name"];
  const version = value["version"];
  if (typeof name !== "string" || typeof version !== "string") {
    return undefined;
  }
  return { name, version, license: licenseOf(value) };
}

/** `license` の欄（文字列か、`type` を持つ古い形か、`licenses` の並び）を式にまとめる。 */
function licenseOf(record: Record<string, unknown>): string | null {
  const license = record["license"];
  if (typeof license === "string") {
    return license;
  }
  if (isRecord(license) && typeof license["type"] === "string") {
    return license["type"];
  }
  const licenses = record["licenses"];
  if (Array.isArray(licenses)) {
    const parts: string[] = [];
    for (const entry of licenses) {
      if (isRecord(entry) && typeof entry["type"] === "string") {
        parts.push(entry["type"]);
      }
    }
    if (parts.length > 0) {
      return parts.join(" OR ");
    }
  }
  return null;
}

/** 使い方。 */
const USAGE = "usage: pnpm ward npm-deps [<dir>...]";

/** コマンドの入口。`args` は依存を見るパッケージのディレクトリ（ルートから。省くとルートと `ward/`）。 */
export async function run(root: string, args: readonly string[]): Promise<number> {
  const start = startCommand(args, { positionals: true }, USAGE);
  if (start !== undefined) {
    return start;
  }
  try {
    return await checkDependencies(root, args.length === 0 ? [".", "ward"] : args);
  } catch (error) {
    console.error(describeError(error));
    return 1;
  }
}

/** パッケージのディレクトリ `dir`（ルートから）の `package.json` のパス。 */
function manifestOf(root: string, dir: string): string {
  return dir === "." ? join(root, "package.json") : join(root, dir, "package.json");
}

/** `dirs` のパッケージの直接の依存と、間接を含むすべての依存のライセンスを確かめる。 */
async function checkDependencies(root: string, dirs: readonly string[]): Promise<number> {
  let failures = 0;
  let total = 0;
  const seen: string[] = [];
  for (const dir of dirs) {
    const path = manifestOf(root, dir);
    const where = dir === "." ? "package.json" : `${dir.replace(/\\/gu, "/")}/package.json`;
    let packageText: string;
    try {
      packageText = await readFile(path, "utf8");
    } catch (error) {
      throw new Error(`cannot read ${where}: ${describeError(error)}`, { cause: error });
    }
    const dependencies = directDependenciesText(packageText, where);
    total += dependencies.length;
    seen.push(where);
    const directFailures = directDependencyFailures(dependencies, ALLOWED_DEPENDENCIES, where, dir);
    failures += directFailures.length;
    for (const failure of directFailures) {
      console.error(failure);
    }
  }
  if (failures === 0) {
    console.log(
      `direct dependencies: ${total.toString()} in ${seen.join(", ")}; the allowed list allows all and every version is pinned (a workspace link is not an outside dependency)`,
    );
  }

  if (!(await isDirectory(join(root, "node_modules", ".pnpm")))) {
    console.error(
      "node_modules is missing: run `pnpm install --frozen-lockfile` in the repository root",
    );
    return 1;
  }
  const packages = await installedPackages(join(root, "node_modules"));
  const licenseProblems = licenseFailures(packages);
  const breakdown = licenseBreakdown(packages)
    .map((entry) => `${entry.license} ${entry.count.toString()}`)
    .join(", ");
  if (licenseProblems.length === 0) {
    console.log(
      `licenses: ${packages.length.toString()} packages; ${breakdown}; none outside the allowed set`,
    );
  } else {
    failures += licenseProblems.length;
    for (const problem of licenseProblems) {
      console.error(problem);
    }
    console.log(`licenses: ${packages.length.toString()} packages; ${breakdown}`);
  }
  return failures === 0 ? 0 : 1;
}
