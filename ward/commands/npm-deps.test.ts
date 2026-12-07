// `ward npm-deps` の読みと判定。外部のプロセスは起こさず、記録したテキストの見本を読む。
import { deepStrictEqual, strictEqual } from "node:assert";
import { test } from "node:test";

import {
  directDependenciesText,
  directDependencyFailures,
  licenseAllowed,
  licenseBreakdown,
  licenseFailures,
  type DirectDependency,
  type InstalledPackage,
} from "./npm-deps.ts";
import { type AllowedDependency } from "../rules/allowed-dependencies.ts";

/** 依存の許可の一覧の見本（`allowed-dependencies.ts` と同じ形の写し）。 */
const ALLOWED: readonly AllowedDependency[] = [
  { name: "@biomejs/biome", reason: "formatting" },
  { name: "@types/node", reason: "the Node.js standard-module types" },
  { name: "koffi", reason: "the Win32 calls", directories: ["zaako"] },
  { name: "oxlint", reason: "lint" },
  { name: "oxlint-tsgolint", reason: "types" },
  { name: "typescript", reason: "type checking" },
];

/** ルートの `package.json` の見本（開発の依存だけ）。 */
const PACKAGE_JSON = `{
  "name": "cardsim-ward",
  "private": true,
  "type": "module",
  "devDependencies": {
    "@biomejs/biome": "2.6.9",
    "@types/node": "26.6.11",
    "oxlint": "1.96.0",
    "oxlint-tsgolint": "7.0.2009",
    "typescript": "7.0.2"
  }
}
`;

await test("every dependency section is read", () => {
  const dependencies = directDependenciesText(`{
    "dependencies": { "a": "1.2.3" },
    "devDependencies": { "b": "2.3.4" },
    "optionalDependencies": { "c": "3.4.5" }
  }`);
  deepStrictEqual(dependencies, [
    { name: "a", version: "1.2.3", place: "dependencies" },
    { name: "b", version: "2.3.4", place: "devDependencies" },
    { name: "c", version: "3.4.5", place: "optionalDependencies" },
  ]);
});

await test("the recorded package.json of the ward dependencies passes", () => {
  const dependencies = directDependenciesText(PACKAGE_JSON);
  strictEqual(dependencies.length, 5);
  deepStrictEqual(directDependencyFailures(dependencies, ALLOWED), []);
});

await test("an allowed dependency passes in the directory it is allowed in", () => {
  const dependencies = directDependenciesText('{ "dependencies": { "koffi": "3.4.0" } }');
  deepStrictEqual(
    directDependencyFailures(dependencies, ALLOWED, "zaako/package.json", "zaako"),
    [],
  );
});

await test("a dependency allowed for one package fails in another", () => {
  // 違反の例：`koffi` を `zaako` の外の package.json に足す。
  const dependencies = directDependenciesText(
    '{ "dependencies": { "koffi": "3.4.0" } }',
    "yard/package.json",
  );
  deepStrictEqual(directDependencyFailures(dependencies, ALLOWED, "yard/package.json", "yard"), [
    "yard/package.json: dependencies.koffi is only allowed in zaako (not in yard)",
  ]);
});

await test("an unpinned version fails", () => {
  // 固定でない版の見本。
  const dependencies = directDependenciesText('{ "devDependencies": { "typescript": "^7.0.2" } }');
  const failures = directDependencyFailures(dependencies, ALLOWED);
  strictEqual(failures.length, 1);
  strictEqual(
    failures[0],
    "package.json: devDependencies.typescript is ^7.0.2; write the exact version without ^ or ~",
  );
});

await test("a dependency outside the allowed list fails", () => {
  // 一覧に無い直接の依存の見本。
  const dependencies = directDependenciesText('{ "dependencies": { "left-pad": "1.0.0" } }');
  const failures = directDependencyFailures(dependencies, ALLOWED);
  strictEqual(failures.length, 1);
  strictEqual(
    failures[0],
    "package.json: dependencies.left-pad is not in the allowed list (ward/rules/allowed-dependencies.ts; add a dependency only with the user's agreement)",
  );
});

await test("a license outside the allowed set fails", () => {
  // 集合の外のライセンスの見本。
  const packages: readonly InstalledPackage[] = [
    { name: "allowed", version: "1.0.0", license: "MIT" },
    { name: "outside", version: "2.0.0", license: "GPL-3.0" },
    { name: "unknown", version: "3.0.0", license: null },
  ];
  deepStrictEqual(licenseFailures(packages), [
    "outside@2.0.0: license GPL-3.0 is outside the allowed set",
    "unknown@3.0.0: no license",
  ]);
});

await test("the permissive expressions pass and the others fail", () => {
  for (const expression of [
    "MIT",
    "Apache-2.0",
    "MIT OR Apache-2.0",
    "MIT AND Apache-2.0",
    "(MIT OR Apache-2.0)",
    "MPL-2.0",
    "Apache-2.0 AND (MIT OR BSD-3-Clause)",
    "blessing",
  ]) {
    strictEqual(licenseAllowed(expression), true, expression);
  }
  for (const expression of [
    "GPL-3.0",
    "MIT AND GPL-3.0",
    "MIT AND (GPL-3.0 OR LGPL-3.0)",
    "Apache-2.0 WITH LLVM-exception",
    "UNLICENSED",
    "",
  ]) {
    strictEqual(licenseAllowed(expression), false, expression);
  }
});

await test("the breakdown counts each license expression", () => {
  const packages: readonly InstalledPackage[] = [
    { name: "a", version: "1.0.0", license: "MIT" },
    { name: "b", version: "2.0.0", license: "MIT OR Apache-2.0" },
    { name: "c", version: "3.0.0", license: "MIT" },
  ];
  deepStrictEqual(licenseBreakdown(packages), [
    { license: "MIT", count: 2 },
    { license: "MIT OR Apache-2.0", count: 1 },
  ]);
});

await test("a dependency with a pinned prerelease version passes", () => {
  const dependencies: readonly DirectDependency[] = [
    { name: "typescript", version: "7.0.2-rc.1", place: "devDependencies" },
  ];
  deepStrictEqual(directDependencyFailures(dependencies, ALLOWED), []);
});

await test("a workspace link is not an outside dependency", () => {
  const dependencies: readonly DirectDependency[] = [
    { name: "cardsim-ward", version: "workspace:*", place: "dependencies" },
  ];
  deepStrictEqual(directDependencyFailures(dependencies, ALLOWED), []);
});

await test("the failures name the manifest they come from", () => {
  const dependencies: readonly DirectDependency[] = [
    { name: "left-pad", version: "1.0.0", place: "dependencies" },
  ];
  deepStrictEqual(directDependencyFailures(dependencies, ALLOWED, "other/package.json"), [
    "other/package.json: dependencies.left-pad is not in the allowed list (ward/rules/allowed-dependencies.ts; add a dependency only with the user's agreement)",
  ]);
});
