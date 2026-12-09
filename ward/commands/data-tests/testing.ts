// テストの共有ヘルパー。
import { check, formatViolation } from "./data-tests.ts";

/** パスと中身の組を検査し、違反を1行ずつ返す。 */
export function found(files: readonly (readonly [string, string])[]): readonly string[] {
  return check(files.map(([path, source]) => ({ path, source }))).map(formatViolation);
}
