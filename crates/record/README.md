# cardsim-record

対局を `.kamo` の記録に書き（`Recorder`）、記録を `CardDb` で再生する（`replay`）。

記録の型と文法は `cardsim-kamo` が持つ。

## メタレコード

| 一般名         | 種別            | 関心             | 主たる不変条件                             |
| -------------- | --------------- | ---------------- | ------------------------------------------ |
| cardsim-record | Functional Core | 対局の記録と再生 | 記録した対局を再生すると記録と一致すること |

## 不変条件

- `Recorder` が書いた記録は、同じ `CardDb` で再生すると、盤面のハッシュと結果がすべて記録と一致する。
- 再生は渡された `CardDb` で計算するだけ。記録の環境に合う `CardDb` を選ぶのは呼び出し側。

## 知識

- 対局の行動と、記録の行の対応を知る。
- デッキが合法か、記録をどこに保存するかを知らない。

## 例

```rust
use cardsim_core::{CardDb, Game};
use cardsim_record::{Format, Recorder, SeatInput, replay};

/// 最初の合法手を選び続ける対局を記録し、再生して記録と一致するかを確かめる。
fn record_and_replay(db: &CardDb, mut game: Game, seats: [SeatInput; 2], format: Format) -> bool {
    let mut recorder = Recorder::new(&game, seats, format).expect("the new game is sealed");
    while !game.is_over() {
        let action = game.legal_actions(db)[0];
        let before = game.clone();
        game.step(db, action).expect("a legal action applies");
        recorder.record(&before, action, &game).expect("the action is recorded");
    }
    let record = recorder.finish(&game);
    replay(db, &record).is_ok_and(|replayed| replayed.agrees())
}
```
