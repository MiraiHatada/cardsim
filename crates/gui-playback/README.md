# cardsim-gui-playback

対局検証の盤面で、演出の再生を管理する。

経過時間を渡すと、表示する盤面、再生中の動き、操作を受け付けるかどうかを返す。描画はせず、時計も持たないので、ウィンドウを開かずにテストできる。

## メタレコード

| 一般名               | 種別             | 関心                   | 主たる不変条件                                       |
| -------------------- | ---------------- | ---------------------- | ---------------------------------------------------- |
| cardsim-gui-playback | Imperative Shell | 盤面の演出のタイミング | 表示が最新の盤面に追いつくまで、対局の操作を受け付けない |

## 不変条件

- 表示が最新の盤面に追いつくまで、対局の操作を受け付けない。受け付けなかった操作を、後から実行することもない。
- 経過時間をまとめて渡しても、細かく分けて渡しても、結果は同じになる。
- 非公開の手札や選択の内容によって、表示、タイミング、操作の可否が変わることはない。
- CPUの手は、前の手の演出と手の間隔が終わってから、一度だけ対局に反映する。

## 知識

- 演出ごとの長さと、同時に再生する演出のまとめ方を知る。
- 画面上の座標、色、現在時刻を知らない。
- 何を公開してよいかを知らない。`cardsim-app` が公開範囲を適用した値だけを受け取る。

## 例

```rust
use std::time::Duration;

use cardsim_app::{Action, Match, Visibility};
use cardsim_gui_playback::{Director, Policy};

/// ターンを終了し、盤面が最新になるまで演出を進める。
fn end_turn(m: &mut Match) {
    let visibility = Visibility {
        hand_face_up: [true, true],
    };
    let mut director = Director::new(m, visibility, Policy::default(), 0);
    if director.operate(m, |m| m.apply(Action::EndTurn)) {
        while !director.caught_up(m) {
            director.advance(m, Duration::from_millis(16));
        }
    }
}
```
