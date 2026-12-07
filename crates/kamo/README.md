# cardsim-kamo

Kifu of Actions, Metadata, and Observations 形式（`.kamo`）の読み書き。

デッキだけを記述する部分形式（deck-of-kamo `.damo`）も扱う。
`.kamo` は再生できる対局を表す形式で、このクレートはその形式に従う文字列と Rust の型を相互に変換する。ファイルは開かない。

ファイル形式の定義は [`spec.md`](./spec.md) を正とする。

## メタレコード

| 一般名       | 種別            | 関心                       | 主たる不変条件                         |
| ------------ | --------------- | -------------------------- | -------------------------------------- |
| cardsim-kamo | Functional Core | 記録とデッキの文字列の形式 | 読めたものを書き直すと同じになる       |

## 不変条件

- 読めた `.kamo`・`.damo` を書き直すと、空白行を除いて一字一句同じになる。
- 読み手は正規形でない入力をエラーにする。空白行は無視する。
- 注釈（`[…]` の生成の注釈と `;` の自由な注釈）を落とさない。再生成を頼まれない限り、読んだままに書く。例外は `rewrite_deck_without_annotations` で、注釈をすべて消して書き直す（公開版の書き出しが使う）。

## 知識

- 文法、記録のハッシュ、盤面のハッシュとその元になる盤面の文字列を知る。
- デッキや記録が正しいか（合法なデッキか、ルールどおりの対局か）、ファイルI/O、カードの名前を知らない。

## 例

```rust
use cardsim_kamo::{parse_deck, write_deck};

/// `.damo` の文字列を読んで書き直す。空白行を除いて、入力と同じ文字列に戻る。
fn round_trip(text: &str) -> Result<String, cardsim_kamo::ReadError> {
    let deck = parse_deck(text)?;
    Ok(write_deck(&deck))
}
```
