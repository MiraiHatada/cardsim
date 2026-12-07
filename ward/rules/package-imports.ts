// `ward` をパッケージ名で import してよいパッケージ（リポジトリのルートからのディレクトリ）。
//
// ほかのパッケージどうしは import しない。`ward` を import してよいのは、この表にあり、`package.json` で依存を宣言したパッケージだけ。
// 足すときはユーザーと合意してから、ここに1行足す。
/** `ward` を import してよいパッケージ。 */
export interface AllowedImport {
  /** import する側のパッケージのディレクトリ（リポジトリのルートから）。 */
  readonly from: string;
  readonly reason: string;
}

export const ALLOWED_IMPORTS: readonly AllowedImport[] = [
  {
    from: "yard",
    reason: "the export shares the rules of ward",
  },
];
