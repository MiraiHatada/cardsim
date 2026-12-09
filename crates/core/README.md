# cardsim-core

Shadowverse: Worlds Beyond の対局をシミュレーションする純粋なゲームロジック。

盤面（`Game`）、行動（`Action`）、カードの定義（`CardDb`・`CardDef`）と、能力をデータで表す型（`Effect`・`Trigger` など）を持つ。

## メタレコード

| 一般名       | 種別            | 関心        | 主たる不変条件                     |
| ------------ | --------------- | ----------- | ---------------------------------- |
| cardsim-core | Functional Core | ゲームの1局 | ゲームが決定的に再現可能であること |

## 不変条件

- 渡された `(CardDb, 両者のデッキ, 乱数シード)` で対局がルールどおり決定的に進む。乱数の状態は `Game` が持つ。
- 盤面は `Game::step` に渡した合法手でだけ変わる。合法でない行動は `ActionError` を返して盤面を変えない。
- `Game::legal_actions` は合法手を過不足なく列挙する。上位クレートはこれを行動のマスクに使う。
- 場の並びは出た順（その側の0番が最も古い）。手札の並びには意味がある。
- 隠れた領域の出来事の記録（`Trace`）と1手の途中経過（`Game::step_recording`）は盤面に含まれず、`Game::state_hash` にも等値比較にも入らない。

## 知識

- Shadowverse: Worlds Beyond の対局の進行ルールを知る。
- デッキの形式、デッキの合法さ、環境、調整パッチを知らない。
- カードの定義を持たない（呼び出しのたびに `CardDb` を借りる）。

## 例

```rust
use cardsim_core::{CardDb, CardId, Game};

/// 取りうる合法手の先頭を選び続けて終局まで進める。
fn play(db: &CardDb, decks: [Vec<CardId>; 2]) -> Game {
    let mut game = Game::new(db, decks, 123456).expect("the decks start a game");
    while !game.is_over() {
        let action = game.legal_actions(db)[0];
        game.step(db, action).expect("a legal action applies");
    }
    game
}
```
