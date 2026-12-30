// `package.json` の直接の依存として使ってよいパッケージと、入れる理由。
// 足すときはユーザーと合意してから、ここに1行足す。
/** 許可の一覧の1行。 */
export interface AllowedDependency {
  readonly name: string;
  readonly reason: string;
  /**
   * 使ってよいパッケージのディレクトリ（リポジトリのルートから。`"."` はルート）。
   * 省くとどのパッケージでもよい。ルートの開発の依存はこの欄を持たない。
   */
  readonly directories?: readonly string[];
}

export const ALLOWED_DEPENDENCIES: readonly AllowedDependency[] = [
  {
    name: "@biomejs/biome",
    reason: "run only as the formatter",
  },
  {
    name: "@types/node",
    reason: "the Node.js standard-module types; do not declare them by hand",
  },
  {
    name: "@types/react",
    reason: "the React types for the loop page",
    directories: ["zaako"],
  },
  {
    name: "@types/react-dom",
    reason: "the React DOM types for the loop page",
    directories: ["zaako"],
  },
  {
    name: "@vitejs/plugin-react",
    reason: "the JSX transform that vite uses for the loop page",
    directories: ["zaako"],
  },
  {
    name: "koffi",
    reason:
      "the Win32 calls that the Node standard library does not have (the loop, and the processor limit of ward)",
    directories: ["ward", "zaako"],
  },
  {
    name: "oxlint",
    reason: "run only as the type-aware linter",
  },
  {
    name: "oxlint-tsgolint",
    reason: "the type analysis used by the oxlint type-aware rules",
  },
  {
    name: "playwright-core",
    reason: "the loop page screenshots, driven through the installed Edge",
    directories: ["zaako"],
  },
  {
    name: "react",
    reason: "draws the loop page",
    directories: ["zaako"],
  },
  {
    name: "react-dom",
    reason: "puts the loop page into the browser document",
    directories: ["zaako"],
  },
  {
    name: "typescript",
    reason: "run only as the type checker (tsc)",
  },
  {
    name: "vite",
    reason: "builds the loop page into static files that the loop server returns",
    directories: ["zaako"],
  },
  {
    name: "zod",
    reason: "the schema of the state files that the loop reads and writes",
    directories: ["zaako"],
  },
];
