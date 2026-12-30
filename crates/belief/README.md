# cardsim-belief

観測者（対局のどちらかのプレイヤー）から見た相手の隠れた情報（手札・デッキ）とその候補。

盤面から観測者の知識（`PlayerKnowledge`）を取り出す。
その知識と相手デッキの事前分布（`DeckPrior`）と乱数シードから、隠れた所を埋めた完全な盤面の候補（`Candidate`）を作る。
候補が知識と矛盾しないかは `check` で検査する。

## メタレコード

| 一般名         | 種別            | 関心                     | 主たる不変条件                         |
| -------------- | --------------- | ------------------------ | -------------------------------------- |
| cardsim-belief | Functional Core | 観測者から見た隠れた情報 | 候補が観測者の知識だけから作られること |

## 不変条件

- 候補は知識と事前分布と乱数シードだけから作り、同じ入力なら同じ候補を返す。
- `PlayerKnowledge::observe` が盤面から取り出すのは、観測者に見える値と観測者が知っている値だけ。
- 実際の対局から作った仮説（`Hypothesis::from_truth`）は、検査のどの項目にも矛盾しない。
- 「いつ引いたか」などの見込みは、候補の選びやすさを変えるだけで、可能性を消すことには使わない。消してよいのは、観測者の知識から起こりえないと言い切れるものだけ。
- 実際の対局で起きた展開は、いつでも候補になりうる。

## 知識

- 観測者に見える盤面と、観測者が知っている値（自分の手札、公開されたデッキリストなど）を知る。
- 相手のデッキの中身を知らない。事前分布として受け取る。
- 相手のカードが初期デッキの何番目にあったか、相手が秘密の処理を何回したかを知らない。相手のカードと秘密の処理は、観測者に初めて見えたときに振り直した番号で見分ける。
- 候補のうちどれが真かを知らない。候補の重みづけと選び方は、使う側（エージェント）が決める。

## 例

```rust
use cardsim_belief::{KnownList, PlayerKnowledge, check, generate};
use cardsim_core::{CardDb, CardId, Game, Seat};

/// 先手から見た候補を1つ作り、先手の知識と矛盾しないかを確かめる。
fn one_candidate(db: &CardDb, game: &Game, opponent_deck: Vec<CardId>) -> bool {
    let knowledge = PlayerKnowledge::observe(game, Seat::First).expect("the first player can observe");
    let prior = KnownList::new(opponent_deck);
    let candidate = generate(db, &knowledge, &prior, 7).expect("a candidate");
    check(db, &knowledge, &candidate.hypothesis).failures.is_empty()
}
```
