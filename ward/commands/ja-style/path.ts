// `ja-style` が見るファイルの種類と、パスの分類。
export const RUST: readonly string[] = ["rs"];
export const PYTHON: readonly string[] = ["py"];
export const POWERSHELL: readonly string[] = ["ps1", "psm1", "psd1"];
export const TYPESCRIPT: readonly string[] = ["ts"];
export const TOML: readonly string[] = ["toml"];
export const YAML: readonly string[] = ["yaml", "yml"];
export const MARKDOWN: readonly string[] = ["md"];

/** 文書として見る `.md` の先頭のディレクトリ。 */
const DOC_ROOTS: readonly string[] = ["dev", "docs", "crates"];

// ward-ignore refs: 検査しない、作業の記録のディレクトリ
const RECORD_DIRECTORIES: readonly string[] = ["dev/archive/", "dev/sessions/"];

/** 検査するファイルか。 */
export function inScope(path: string): boolean {
  if (RECORD_DIRECTORIES.some((directory) => path.startsWith(directory))) {
    return false;
  }
  const extension = suffix(path);
  if (
    inList(extension, RUST) ||
    inList(extension, PYTHON) ||
    inList(extension, POWERSHELL) ||
    inList(extension, TYPESCRIPT) ||
    inList(extension, TOML) ||
    inList(extension, YAML)
  ) {
    return true;
  }
  if (!inList(extension, MARKDOWN)) {
    return false;
  }
  const parts = path.split("/");
  const name = parts[parts.length - 1] ?? "";
  if (name.toLowerCase().startsWith("readme")) {
    return true;
  }
  return DOC_ROOTS.includes(parts[0] ?? "");
}

/** 設定ファイル（toml・yaml）か。 */
export function isConfigFile(path: string): boolean {
  const extension = suffix(path);
  return inList(extension, TOML) || inList(extension, YAML);
}

/** Markdown のファイルか。 */
export function isMarkdown(path: string): boolean {
  return inList(suffix(path), MARKDOWN);
}

/** Python のファイルか。Python の本文は `#` を含むので、印の読み方を変える。 */
export function isPython(path: string): boolean {
  return inList(suffix(path), PYTHON);
}

/** パスの拡張子（小文字、`.` を含まない）。 */
export function suffix(path: string): string {
  const slash = path.lastIndexOf("/");
  const name = slash < 0 ? path : path.slice(slash + 1);
  const dot = name.lastIndexOf(".");
  return dot <= 0 ? "" : name.slice(dot + 1).toLowerCase();
}

/** 値が一覧にあるか。 */
export function inList(value: string, list: readonly string[]): boolean {
  return list.includes(value);
}
