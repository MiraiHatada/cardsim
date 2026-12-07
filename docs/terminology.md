# 用語対応表

公式サイトが公開しているカード一覧のデータの用語を、日本語の正式名から公式英語名とコードの代表例へ引く。過去の弾やトークンに現れる語も含む。

ここに書く名前とIDは、公式サイトが誰にでも公開しているカード一覧のデータと、公式サイトのページの表記から取った。ゲームのプログラムや通信を調べて得たものではない。

- [arch:naming.official-terms] クラス・カードの種類・キーワード・タイプを分類し、日本語と公式英語を同じ名前空間のIDで対応づける。コード欄は用語を調べるための代表例とする。

## 読み方

- 「公式ID」はカード一覧のデータの欄を表す。`class` はクラスID、`skill` は `skill_names`、`replace` は `skill_replace_text_names`、`tribe` は `tribe_names` の欄のID。`type` はカードの種類を表す `common.type` の欄のID。
- 「公式英語」は公式の英語表示名。空白・ハイフン・単複数をそのまま書き、コードの綴りと区別する。
- 「コード」は代表例。専用の型・定数があることや、実装の網羅性を表さない。`—` は専用の識別子を挙げない欄で、機能が無いという意味ではない。
- 日本語のクラス名はコメントと文書で使い、コードでは英語の短い名前を使う。公式英語のクラス名は `Forestcraft` などの正式名で、コードの `Forest` はその短縮形。
- ルールの本文は正規のルール項目を正とする。この表は分類・役割・混同しやすい点だけを扱う。

## クラス

公式英語の根拠は公式サイトの Class Characteristics のクラス名。IDはカード一覧のデータの `common.class`。

| 日本語       | 公式英語    | 公式ID  | コード           |
| ------------ | ----------- | ------- | ---------------- |
| ニュートラル | Neutral     | class 0 | `Class::Neutral` |
| エルフ       | Forestcraft | class 1 | `Class::Forest`  |
| ロイヤル     | Swordcraft  | class 2 | `Class::Sword`   |
| ウィッチ     | Runecraft   | class 3 | `Class::Rune`    |
| ドラゴン     | Dragoncraft | class 4 | `Class::Dragon`  |
| ナイトメア   | Abysscraft  | class 5 | `Class::Abyss`   |
| ビショップ   | Havencraft  | class 6 | `Class::Haven`   |
| ネメシス     | Portalcraft | class 7 | `Class::Portal`  |

## カードの種類

英語名は公式サイトの Card Types の種別名を単数形で記す（見出しの Followers・Spells・Amulets に対応）。IDはカード一覧のデータの `common.type`。クレストなどを指定する `specific_effect_type` とは別の欄。

| 日本語       | 英語名（単数形） | 公式ID    | コード               |
| ------------ | ---------------- | --------- | -------------------- |
| フォロワー   | Follower         | type 1    | `CardKind::Follower` |
| スペル       | Spell            | type 4    | `CardKind::Spell`    |
| アミュレット | Amulet           | type 2・3 | `CardKind::Amulet`   |

`CardKind::Crest` はカード一覧のデータの関連する欄から作るこのソフトウェアの内部表現で、上表の `common.type` には含まれない。

## キーワード・能力

カード一覧のデータの `skill_names` は見出し、`skill_replace_text_names` は文面内の置換名を持つ。日本語版と英語版の同じIDを対応させている。

| 日本語             | 公式英語           | 分類               | 公式ID             | コードの代表例                              |
| ------------------ | ------------------ | ------------------ | ------------------ | ------------------------------------------- |
| ファンファーレ     | Fanfare            | 誘発               | skill 1            | `Trigger::Fanfare`                          |
| ラストワード       | Last Words         | 誘発               | skill 2            | `Trigger::LastWords`                        |
| 進化時             | Evolve             | 誘発               | skill 3            | `Trigger::Evolve`                           |
| 攻撃時             | Strike             | 誘発               | skill 4            | `Trigger::Strike`                           |
| 守護               | Ward               | キーワード         | skill 5            | `Keywords::WARD`                            |
| 疾走               | Storm              | キーワード         | skill 6            | `Keywords::STORM`                           |
| 潜伏               | Ambush             | キーワード         | skill 7            | `Keywords::AMBUSH`                          |
| 必殺               | Bane               | キーワード         | skill 8            | `Keywords::BANE`                            |
| ドレイン           | Drain              | キーワード         | skill 9            | `Keywords::DRAIN`                           |
| 覚醒               | Overflow           | 条件               | skill 10           | `Cond::Overflow`                            |
| スペルブースト時   | On Spellboost      | 誘発               | skill 12           | `Trigger::Spellboosted`                     |
| スペルブースト     | Spellboost         | 能力の数値・用語   | replace 12         | `ReserveState::spellboosts`                  |
| カウントダウン     | Countdown          | キーワード         | skill 13           | `CardDef::countdown`                        |
| ネクロマンス       | Necromancy         | 能力               | skill 14           | `Effect::Necromancy`                        |
| 土の秘術           | Earth Rite         | 能力               | skill 15           | `Effect::EarthRite`                         |
| 突進               | Rush               | キーワード         | skill 16           | `Keywords::RUSH`                            |
| 交戦時             | Clash              | 誘発               | skill 17           | `Trigger::Clash`                            |
| エンハンス         | Enhance            | 能力               | skill 18           | `Cond::Enhanced`                            |
| リアニメイト       | Reanimate          | 能力               | skill 19           | `Effect::Reanimate`                         |
| アクセラレート     | Accelerate         | 別の形             | skill 22           | `CardDef::alt_forms`                        |
| 直接召喚           | Invoke             | 能力               | skill 23           | —                                           |
| 結晶               | Crystallize        | 別の形             | skill 24           | `CardDef::alt_forms`                        |
| 融合               | Fuse               | 能力・行動         | skill 25           | `Trigger::Fused` / `FusionFilter`           |
| 連携               | Rally              | 条件               | skill 26           | `Cond::RallyAtLeast`                        |
| 土の印             | Earth Sigil        | タイプ・キーワード | skill 27 / tribe 8 | `Tribes::EARTH_SIGIL`                       |
| コンボ             | Combo              | 条件               | skill 29           | `Value::Combo`                              |
| 威圧               | Intimidate         | キーワード         | skill 30           | `Keywords::INTIMIDATE`                      |
| オーラ             | Aura               | キーワード         | skill 31           | `Keywords::AURA`                            |
| バリア             | Barrier            | キーワード         | skill 32           | `Keywords::BARRIER`                         |
| 超進化時           | Super-Evolve       | 誘発               | skill 33           | `Trigger::SuperEvolve`                      |
| モード             | Mode               | 選択               | skill 34           | `ChoiceFilter::Mode`                        |
| アクト             | Engage             | 能力・行動         | skill 35           | `Action::Engage` / `Trigger::Engage`        |
| クレスト           | Crest              | リーダーエリア     | skill 36           | `Effect::GainCrest`                         |
| アポカリプスデッキ | Apocalypse Deck    | 特別なデッキ       | skill 38           | —                                           |
| 信仰               | Faith              | リーダーエリア     | skill 39           | `CardDef::faith` / `FaithDef`               |
| マゼルベインデッキ | Mjerrabaine Deck   | 特別なデッキ       | skill 40           | —                                           |
| 奥義               | Skybound Art       | 能力               | skill 41           | `Cond::GaugeAtLeast` / `skybound_art`       |
| 解放奥義           | Super Skybound Art | 能力               | skill 42           | `Cond::GaugeAtLeast` / `super_skybound_art` |
| 証拠               | Clue               | タイプ・キーワード | skill 44 / tribe 21 | `Tribes::CLUE` / `SigilKind::Clue`          |

`FusionFilter`・`Trigger::Fused` は Fuse の自然な名詞形・過去形で、公式表示の `Fuse` とは綴りが異なる。`SuperEvolve` は識別子なのでハイフンを使わない。`LastWords` は識別子、`Last Words` は公式表示、`last_words` はeyeの能力バッジ名。

## タイプ

IDはカード一覧のデータの `tribe_names`。コードのローカル定数はスクリプト内のタイプ判定に使う。

| 日本語           | 公式英語    | 公式ID   | コードの代表例        |
| ---------------- | ----------- | -------- | --------------------- |
| 兵士             | Officer     | tribe 2  | `Tribes::OFFICER`     |
| ルミナス         | Luminous    | tribe 3  | `Tribes::LUMINOUS`    |
| レヴィオン       | Levin       | tribe 4  | `Tribes::LEVIN`       |
| 妖精             | Pixie       | tribe 5  | `Tribes::PIXIE`       |
| 死者             | Departed    | tribe 6  | `Tribes::DEPARTED`    |
| 土の印           | Earth Sigil | tribe 8  | `Tribes::EARTH_SIGIL` |
| マナリア         | Mysteria    | tribe 11 | `MYSTERIA`            |
| ゴーレム         | Golem       | tribe 12 | `GOLEM`               |
| 式神             | Shikigami   | tribe 13 | `SHIKIGAMI`           |
| アーティファクト | Artifact    | tribe 14 | `Tribes::ARTIFACT`    |
| 人形             | Puppetry    | tribe 15 | `Tribes::PUPPETRY`    |
| 海洋             | Marine      | tribe 17 | `Tribes::MARINE`      |
| 財宝             | Loot        | tribe 18 | `Tribes::LOOT`        |
| アサイラント     | Encroacher  | tribe 19 | `Tribes::ENCROACHER`  |
| アナテマ         | Anathema    | tribe 20 | `ANATHEMA`            |
| 証拠             | Clue        | tribe 21 | `Tribes::CLUE`        |

`MYSTERIA`・`GOLEM`・`SHIKIGAMI`・`ANATHEMA` は `rune.rs` のローカル定数。タイプ名と同じ語を含むカード名・カードID定数は別に扱う。

## 混同しやすい内部概念

| 用語・役割             | 公式英語      | コード                                          | 区別                                                    |
| ---------------------- | ------------- | ----------------------------------------------- | ------------------------------------------------------- |
| アクトを使った状態     | Engage        | `Unit::engage_used`                             | 能力名の `Engage` と状態の `engage_used` を区別する。   |
| 交戦相手               | —             | `Target::Engaged`                               | 戦闘で交戦している相手。`engage_used` とは別。          |
| 通常の攻撃             | —             | `Action::Attack`                                | 公式キーワードの `Strike`（攻撃時）とは別の行動。       |
| スペルブーストの出来事 | On Spellboost | `Trigger::Spellboosted`                         | 公式の置換名は `Spellboost`。能力名と出来事を混ぜない。 |
| 融合の素材             | Fuse          | `FusionFilter` / `ChoiceFilter::FusionMaterial` | 融合処理の名詞形。公式表示は `Fuse`。                   |
| 奥義ゲージ             | Skybound Art  | `Cond::GaugeAtLeast`                            | ゲージの条件は内部表現。公式の能力名は `Skybound Art`。 |
| 弾                     | Card Set      | `cardsim_core::CardSet`                         | カードの集合（ベーシックが0、第1弾が1…）。ローテーションで使える弾は `CardSet::card_sets` が返す。カードIDの1〜3桁目の弾がこれで、トークンの弾（900）は `CardSetSlot::Token`。公式の英語表示のカード一覧のデータは `card_set_names` に弾の名前を持つ。 |
| リビジョン             | —             | `Environment::revision`                         | 弾の中のパッチの連番（`u8`）。0は弾の最初の状態。 |
| 環境                   | —             | `Environment`（`card_set`・`revision`）        | 弾とリビジョンの組。`10.3` と書き、CLIの `--env 10.3` と `.kamo` の `environment:10.3` が同じものを指す。 |
| パッチ                 | —             | `PATCH(10,3)`（`Environment::patch_name`）      | 環境10.2から10.3への変更。1回のメンテナンスのカードの調整。 |

奥義ゲージは内部表現で、持ち主のターン数 `turns_taken` と、手札のカードが記録した進化回数 `evolutions_seen` の合計。
`Cond::GaugeAtLeast(n)` はプレイ時に得た値がn以上か判定する。

## 外に出る名前

- [arch:naming.external-names] プロセスの外に出る名前（`.kamo` の `agent`・`class`・`source`・`result` の語、eye の入力と正解のラベル、数値化の特徴名、Python の観測のキー）は、上の表の公式英語をコードの綴りにしたもので書く（`abyss`・`engage`・`last_words`・`skybound_art`）。1つのものに名前は1つ。
  - 読むときに正規化するのは大文字と小文字、前後の空白だけで、ほかの名前はエラーにする。eye のクラスの入力は `neutral`・`forest`・`sword`・`rune`・`dragon`・`abyss`・`haven`・`portal`。
  - 正規の文書の項目の名前（`rule:ougi.*` など）は、コードの語とは別の安定した参照の名前で、コードの語に合わせて変えない。

## eyeの能力バッジ名

serve と read の `reading` の `board.slot.ability_badges` と `labels.json` の `ability_badge` は次の5つ。`none` は「アイコンが出ていない」で、能力を持たないことを意味しない。

| 表示名       | 意味                             | コード                    |
| ------------ | -------------------------------- | ------------------------- |
| `last_words` | 【ラストワード】                 | `AbilityBadge::LastWords` |
| `turn_flag`  | ターンの開始時・終了時に働く能力 | `AbilityBadge::TurnFlag`  |
| `bane`       | 【必殺】                         | `AbilityBadge::Bane`      |
| `drain`      | 【ドレイン】                     | `AbilityBadge::Drain`     |
| `engage`     | 【アクト】                       | `AbilityBadge::Engage`    |

## 根拠と範囲

- 対象は、公式サイトのカード一覧のデータの `skill_names`・`skill_replace_text_names`・`tribe_names` のうち名前が空でないもの（`tribe_names` の0の「-」を除く）。英語は、公式サイトの英語表示のカード一覧のデータの同じIDで照合する。弾が増えて語が増えたら足す。
- クラス名は、公式サイトの英語版のデッキの説明のページにある Class Characteristics の `Class:` 表記。カードの種類は同じページの Card Types の Follower・Spell・Amulet。
- 弾の公式英語 Card Set は、公式サイトの英語版の表記。
- 表のコード欄は代表例。`—` は専用の識別子を挙げない欄で、機能が無いという意味ではない。
