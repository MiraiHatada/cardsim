// Cargo の直接の依存として使ってよい外部のクレートと、使ってよい所（パッケージのディレクトリの名前）。
// 純粋な crate（`PURE_CRATES`）は、外部の状態によらないと認めたクレートだけを使える。
// 足すときはユーザーと合意してから、ここに1行足す。
/** 許可の一覧の1行。`places` はパッケージのディレクトリの名前。 */
export interface AllowedCrate {
  readonly name: string;
  readonly places: readonly string[];
}

/** JSONの読み書きを使ってよい所。純粋な crate のうち、使ってよいのは `raw` だけ。 */
export const JSON_PLACES: readonly string[] = [
  "fetch",
  "files",
  "raw",
  "app",
  "runner",
  "vision",
  "eye-lab",
  "gui",
  "mock-site",
  "devtask",
];

/** 純粋な crate のディレクトリ名。 */
export const PURE_CRATES: readonly string[] = [
  "core",
  "cards",
  "data",
  "encode",
  "eumenides",
  "belief",
  "cv",
  "locale",
  "loadout",
  "deckcheck",
  "describe",
  "drift",
  "raw",
  "arena",
  "testcards",
  "kamo",
  "record",
  "nerve",
];

/** `#![no_std]` にした純粋な crate のディレクトリ名。`extern crate std` を書いてはならない。 */
export const NO_STD_CRATES: readonly string[] = [
  "core",
  "cards",
  "data",
  "belief",
  "encode",
  "locale",
  "loadout",
  "deckcheck",
  "describe",
  "drift",
  "raw",
  "kamo",
  "record",
  "nerve",
];

/**
 * `raw` の変換の結果を変えうる serde_json の feature。
 * Cargo は feature を統一するので、1つでも有効なら `raw` の解析の結果がほかの crate の宣言で変わりうる。
 * `preserve_order`・`raw_value`・`unbounded_depth` は、効く型とメソッドを `raw` の `clippy.toml` が禁じるので、ここでは見ない。
 */
export const SERDE_JSON_RESULT_FEATURES: readonly string[] = [
  "arbitrary_precision",
  "float_roundtrip",
];

export const ALLOWED: readonly AllowedCrate[] = [
  { name: "serde", places: JSON_PLACES },
  { name: "serde_json", places: JSON_PLACES },
  // 純粋な crate の `no_std` の表と、種を固定したハッシュ。外部の状態（I/O・時刻・OSの乱数・環境変数）によらない。
  { name: "hashbrown", places: PURE_CRATES },
  { name: "foldhash", places: PURE_CRATES },
  // PNG
  { name: "image", places: ["vision", "eye", "eye-lab", "gui"] },
  // 画像処理と、画像に字を描く。読み手と同じ処理を描く道具は `vision` の関数を呼ぶ。
  { name: "imageproc", places: ["vision", "eye-lab"] },
  { name: "ab_glyph", places: ["vision", "eye-lab"] },
  // Windows の API（画面の撮影など）
  { name: "windows", places: ["vision", "eye", "gui"] },
  // ウィンドウハンドル（`control` のウィンドウの大きさを、前面を取らずに頼む）。
  { name: "raw-window-handle", places: ["gui"] },
  // 画面。版は `=0.12.0` に固定する。
  { name: "gpui-kit", places: ["gui"] },
  // 利用者のデータの SQLite（`bundled`）
  { name: "rusqlite", places: ["store"] },
  // Python のAPI
  // 開発の検査
  { name: "regex", places: ["devtask"] },
  // TypeScript のコメントの位置を本物のパーサで知るため。
  { name: "oxc_allocator", places: ["devtask"] },
  { name: "oxc_parser", places: ["devtask"] },
  { name: "oxc_span", places: ["devtask"] },
  // 取ってきたファイルを固定のSHA-256と照らし合わせる（答え合わせのDLL）。
  { name: "sha2", places: ["eye-lab"] },
  // HTTP。同期で使い、非同期の実行器は入れない。
  { name: "ureq", places: ["fetch"] },
  // 取得物を Zip で持ち込む・書き出す。合意済みで、使う crate はまだ無い。
  { name: "zip", places: [] },
  // 引数の解析（derive）
  {
    name: "clap",
    places: [
      "fetch",
      "files",
      "gui",
      "vision",
      "eye",
      "runner",
      "cli",
      "mock-site",
      "devtask",
      "eye-lab",
      "parser",
      "probe",
    ],
  },
];
