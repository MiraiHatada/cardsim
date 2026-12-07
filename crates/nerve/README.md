# cardsim-nerve

目（`eye`）のプロセスとアプリの間で受け渡す行の型と文法。

目は見えたものと状態を、アプリは命令を、それぞれ1件1行のテキストで標準入出力に流す。このクレートはその行の型と、行を書く関数・読む関数を持つ。

## メタレコード

| 一般名        | 種別            | 関心                     | 主たる不変条件                   |
| ------------- | --------------- | ------------------------ | -------------------------------- |
| cardsim-nerve | Functional Core | 目とアプリの間を流れる行 | 書いた行を読むと同じ値に戻ること |

## 不変条件

- 書いた行をもういちど読むと、同じ値に戻る。
- 壊れた行は読みの誤り（`LineError`）として返し、パニックしない。行を捨てるかどうかは呼び手が決める。
- 知らない種別の行は `Unknown` として返し、知らない欄は読み飛ばす。種別や欄を足しても、古い読み手は壊れない。
- 古い読み手が読み違える変更（文法、値の意味、既知の欄の語）では `PROTOCOL_VERSION` を上げる。目は起動して最初の1行に、この版をハンドシェイクとして書く。

## 知識

- 1行の文法と、目とアプリの間を流れる型を知る。
- 画面の読み方を知らない。読むのは目の側。
- ゲームのルールを知らない。カードはIDで受け渡す。

## 例

```rust
use cardsim_nerve::{Command, Envelope, read_command, write_command};

let envelope = Envelope { seq: 0, time_ms: 12 };
let line = write_command(envelope, &Command::SetInterval { ms: 200 });
let read = read_command(&line).expect("a written line reads back");
assert_eq!(read.command, Command::SetInterval { ms: 200 });
```
