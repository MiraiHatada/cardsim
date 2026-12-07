// 長く回すコマンドの優先度。
//
// `check`・`fullcheck`・`fuzz` は起動のときに自分の優先度を「通常より下」に下げる。子は優先度を継ぐ。
import { constants as osConstants, getPriority, setPriority } from "node:os";

/** 自分の優先度を「通常より下」に下げる。下げるだけで上げない。 */
export function lowerPriority(): void {
  try {
    if (getPriority() < osConstants.priority.PRIORITY_BELOW_NORMAL) {
      setPriority(osConstants.priority.PRIORITY_BELOW_NORMAL);
    }
  } catch {
    // 優先度を変えられない環境では、そのまま回す。
  }
}
