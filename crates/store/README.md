# cardsim-store

利用者のデッキ・対局の記録などを、利用者のDB（SQLite）に保存する。

## メタレコード

| 一般名        | 種別             | 関心           | 主たる不変条件                                          |
| ------------- | ---------------- | -------------- | ------------------------------------------------------- |
| cardsim-store | Imperative Shell | 利用者のデータ | 対局記録は `.kamo` の原文が正で、ほかの欄はそこから作る |

## 不変条件

- 対局記録の正は、正規形の `.kamo` の原文。検索に使う欄は原文から作る。
- 古い版のDBは、開くときに1つのトランザクションの中で最新の版へ移行する。
- デッキと記録の削除は論理削除で行われる。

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
    let id = store.insert_record(text)?;
    let stored = store.record(id)?.ok_or_else(|| "the record is missing".to_string())?;
    Ok(stored.text)
}
```
