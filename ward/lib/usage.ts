// 引数の誤り。
//
// コマンドは誤りを見つけたら `UsageError` を投げ、入口（`run`）の `catch` が受け止めて
// メッセージと使い方を標準エラーに出し、終了コード2で終わる。誤りの形を戻り値に混ぜない。

/** 引数の誤り。メッセージと、必要なら使い方の行を標準エラーに出す。 */
export class UsageError extends Error {
  /** 使い方の行。`undefined` なら出さない。 */
  readonly usage: string | undefined;

  constructor(message: string, usage?: string) {
    super(message);
    this.name = "UsageError";
    this.usage = usage;
  }
}
