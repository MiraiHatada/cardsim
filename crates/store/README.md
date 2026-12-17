# cardsim-store

利用者のデッキ・対局の記録などを、利用者のDB（SQLite）に保存する。

## メタレコード

| 一般名        | 種別             | 関心           | 主たる不変条件                                          |
| ------------- | ---------------- | -------------- | ------------------------------------------------------- |
| cardsim-store | Imperative Shell | 利用者のデータ | 対局記録は `.kamo` の原文が正で、検索の欄はそこから作る |

## 不変条件

- 対局記録の正は、正規形の `.kamo` の原文。原文に書いてある事柄の欄は、必ず原文から作る。
- 原文に無い事柄は、DBだけが持つ。原文を書き換えても変わらない。
- 保存したデッキの版の中身（カードと形式）は書き換えない。デッキを過去の版に戻すときも、その中身を新しい版として保存する。版に付けた型は中身に含めず、後から変えられる。
- 古い版のDBは、開くときに1つのトランザクションの中で最新の版へ移行する。
- デッキの削除は論理削除で行われる。記録もまずごみ箱へ入れ、完全に消せるのはごみ箱の記録だけ。
- 完全に消した記録の番号は、後の記録に使い回さない。
- DBの時刻はUNIXの秒で持ち、画面に出すときに手元の時刻へ直す。

## 知識

- DBのスキーマとその版を知る。
- デッキが合法か、記録がルールどおりの対局かを知らない。

## 例

```rust
use std::path::Path;

use cardsim_store::UserStore;

/// `.kamo` の記録を取り込み、DBに残った原文を読み直す。
fn import(path: &Path, text: &str) -> Result<String, String> {
    let mut store = UserStore::open(path)?;
    let mut write = store.write()?;
    let id = write.insert_record(text)?;
    write.commit()?;
    let stored = store.record(id)?.ok_or_else(|| "the record is missing".to_string())?;
    Ok(stored.text)
}
```
