# cardsim-eye-port

目（`cardsim-eye`）を別のプロセスとして動かし、アプリとの間を取り持つ。

目が読み取った内容をアプリに渡し、アプリからの命令を目に伝える。目が落ちたり固まったりしたときは、自動で再起動する。

## メタレコード

| 一般名           | 種別             | 関心         | 主たる不変条件                         |
| ---------------- | ---------------- | ------------ | -------------------------------------- |
| cardsim-eye-port | Imperative Shell | 目のプロセス | 1つの `EyePort` で動く目は常に1つだけ |

## 不変条件

- 1つの `EyePort` で動く目は常に1つだけ。`start` を何度呼んでも、同じ目が返る。
- 目が読み取った内容は、届いた順にそのままアプリへ渡す。途中で抜けたものがあれば、その数も伝える。
- 目が落ちたり固まったりしたら、アプリに知らせてから自動で再起動する。続けて再起動するのは1回までで、その後10分動き続ければ、また1回できるようになる。
- アプリが自分で止めた目は、自動では再起動しない。
- アプリが落ちたときは、目も一緒に終了する（Windowsのみ）。

## 知識

- 目の起動と終了の手順、目が固まったかどうかの見分け方を知る。
- 目が読み取った内容の意味を知らない。
- カードなどのデータがどこにあるかを知らない。ログの出力先と目に渡す環境変数は、アプリが決める。

## 例

```rust
use std::path::PathBuf;

use cardsim_eye_port::{EyeConfig, EyeError, EyePort, EyeUpdate};

/// 目を起動し、最初の1件が届いたら終了する。
fn first_event(port: &EyePort, log_dir: PathBuf) -> Result<(), EyeError> {
    let eye = port.start(EyeConfig {
        exe: None,
        log_dir,
        env: Vec::new(),
    })?;
    if let Some(updates) = eye.updates() {
        for update in updates {
            if let EyeUpdate::Event { event, missing } = update {
                println!("{event:?} ({missing} missing)");
                break;
            }
        }
    }
    eye.stop()
}
```
