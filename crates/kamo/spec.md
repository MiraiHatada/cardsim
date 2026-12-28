# `.kamo` と `.damo` の言語仕様

`.kamo` は対局の記録を、`.damo` はデッキを、1行ずつ書くための言語です。機械が読む語の並びに、人が読むための注釈を混ぜて書きます。

- 注釈をすべて取り除いても、読めなければなりません。
- 書き手は1つにして、同じ記録はいつも同じ文字列にします。

文法の版は1です。最初のリリースまでは、文法を変えても版を上げません。リリースの後は、文法を変えるたびに版を1つ上げます。

**用語。** この文書で使う言葉です。

- 記録：対局の見出しと本体を持つ `.kamo` のファイルです。種類は2つあります。
  - 再現できる記録（1行目が `kamo 1 record full`）：初手の値から、指し手と値の行だけで盤面を作り直せます。
  - 観測の記録（1行目が `kamo 1 record observed`）：見えた事実の列です。再生はできず、読み返すだけです。
- 仮定のシート：観測の記録に当てた隠れた値を書く `.kamo` のファイルです。`record` の行で記録に結びます。
- デッキ：カードの一覧を持つ `.damo` のファイルです。
- 見出し：記録の始めにある、対局の種類によらない行です。
- 本体：見出しの後の部分です。指し手の行と、その行に字下げして属する値の行・出来事の行を書き、最後に `result` を置きます。
- 区画：`deck` と `end-deck` で囲んだ、デッキの行の並びです。
- 生成の注釈：`[…]` で書き、直前の語に付きます。
- 自由な注釈：`;` から行の終わりまでです。
- 値の行：ランダムに決まった値を書く、字下げした行です。
- 出来事の行：見えた出来事を書く、字下げした行です。
- 子の行：値の行か出来事の行です。直前の字下げの無い行に属します。
- カードの値：カードID、`?`（見えない）、`!`（見えたはずだが読めなかった）のどれかです。
- 位置：手札・場・山札の位置です。数、`?`、`!` のどれかです。
- 席の印：`^`（先攻）か `v`（後攻）です。ターンの持ち主と違う席が判断する指し手の行の頭に置きます。

**読み方。** 以下では、次のように書きます。

- `play` のようなコードの字体は、そのまま書く語です。
- `<…>` は、ほかの規則が決める値です。
- `…` は、繰り返しを表します。

「断る」は、読み手がその入力をエラーにして返すことを言います。

読み手が受け付けるのは、この文書の規則に合い、かつ正規形で書かれた入力だけです。次の入力は断ります。

- 行の種類・キー・値の形を知らない入力
- キーがこの文書の順に並んでいない入力
- 正規形でない入力
- 文法の版が1でない入力
- 記録の種類が許さない行やキーを持つ入力

消した行やキーも、知らない行・キーとして断ります。

初めて読むときは、先に最後の「例」の節でファイルの形を眺めてから、「字句」の節に戻って順に読むのがおすすめです。

## 字句

`[kamo:lexical]`

文字はUTF-8、改行はLFです。ファイルの最後は改行で終わります。

1行は、空白1つで区切った語の並びです。行の頭と終わりの空白は、次のように決まっています。

- 字下げの無い行は、行の頭と終わりに空白を置きません。
- 子の行は、行の頭に空白をちょうど2つ置きます。
- 字下げは1段だけで、子の行は直前の字下げの無い行に属します。

次の行は正規形ではありません。

- 属する行の無い子の行（見出しの中、区画の中）
- 2つ以外の空白で始まる行

再現できる記録で `result` の下に値の行を置いたら、種類に合いません（観測の記録では、`result` の下の出来事の行は正しい書き方です）。

空白だけの行は、読み手が無視します。

語の形は、名前の語・数・ハッシュ・カードの値・位置・`キー:値`・文字列・並び・席の印のどれかです。

- 席の印は `^` か `v` です。行の頭に置く語で、指し手の行（`mulligan` を除く `play` から `end` まで）だけに置けます。ほかの行（子の行・`opening`・`turn`・`mulligan`・見出し）に置いたら断ります。
- 名前の語は `[a-z][a-z0-9-]*` です。行の種類、`first`・`second`・`none`・`done` などがこれを使います。
- 数は10進で書き、頭の0を置きません。`0` はかまいません。範囲は使う場所が決めます。
- `format` の行の `environment` の値は、`<弾>.<リビジョン>` と書き、`.` の前後はそれぞれ数です（例：`environment:10.3`）。
- ハッシュは、小文字の16進16桁ちょうどです。
- カードの値は、数（カードID）、`?`、`!` のどれかです。位置も数、`?`、`!` のどれかです。位置の並びの各値も同じです。
- `キー:値` は、キー・`:`・値を続けた1語です。キーは名前の語で、キーも値も省けません。`:` は1語に1つだけで、引用の外の値には置けません。ただし `state` の値の `{…}` の中では、`:` と `,` を値の字として使います（山札のカードの状態）。`target:3` のように、位置を1語に保ちます。
- 並びは値をカンマで区切り、空白を入れません。空の並びは `-` です。並びの中の値は、その場所が決める形（位置の並びなら位置）をとります。

### 文字列

文字列は `"…"` で書きます。

- 中で使えるエスケープは `\"` と `\\` だけで、ほかの `\` は断ります。
- 改行は含めません。
- `:`・`;`・`[`・`]` は普通の字です。

文字列は、`キー:値` の値か、`deck-name` の位置の引数に置けます。キーにも、ほかの位置の引数にも置きません。

### 生成の注釈と自由な注釈

生成の注釈の書き方です。

- `[` と `]` で囲み、語の後に空白1つを置いて続けます。
- 中で使えるエスケープは `\]` と `\\` だけです。`[` は普通の字です。
- 閉じない `[` は断ります。
- 語に付く注釈は1つまでです。

自由な注釈の書き方です。

- 普通の状態の `;` から行の終わりまでです。
- 注釈だけの行は、次の行（空白だけの行を除く）に結び付きます。
- 行の終わりの注釈は、その行に結び付きます。
- 注釈だけの行は字下げしません。

字句の状態は「普通」「文字列の中」「生成の注釈の中」「状態の `{…}` の中」の4つです。

- `;` と `[` は、普通の状態でだけ意味を持ちます。
- `{…}` は `キー:` の値の頭にだけ置けます。語の途中から始まる `{…}` は断ります。
- `{…}` の中では `:` と `,` は値の字で、空白・`;`・`[`・`"`・入れ子の `{`・閉じた後の字は断ります。
- 字句の段階では、キーの名前を見ません。

## 生成の注釈

`[kamo:annotations]`

生成の注釈のうちカードの名前は、そのカードの値を持つ語の直後に付けます。

- 指し手の行と出来事の行では `id` の語、攻撃の対象のフォロワーは `target-id` の語です。
- 値の行では `dealt`・`drew`・`random deck`・`random hand`・`random unit` の `id` の語と、`random card` の `id` の語です。
- デッキの `card` の行では、カードIDの位置の引数です。
- 山札のカードの状態の `state:` の語には付けません。

例：`attack unit:2 id:11111110 [星読みの見習い] target:leader`、`revealed first id:11111110 [星読みの見習い] via:screen`、`random unit second pos:2 id:11112110 [月影の番人]`、`card 11111110 [星読みの見習い] count:3`。

カードの注釈の中身はカード名だけです。目録に無いカードには付けません。

`turn` の行の注釈は、席のプレイヤーの名前と、節目の語（`進化可能`・`超進化可能`）から作ります（例：`turn 5 first [mokou 進化可能]`）。

- 名前と節目の語は、半角の空白1つでつなぎます。
- 節目の語は、進化と超進化が解禁される自分のターンにだけ付けます。解禁される自分のターン数は、ルールで決まっています [rule:evolve.unlock] [rule:evolve.super-unlock]。
- 席のプレイヤーの名前が空の文字列なら、名前を省きます（例：`turn 4 second [進化可能]`）。
- 名前も節目の語も無ければ、注釈を付けません（空の `[]` は置きません）。

注釈の照らし（行のカード名をデータの名前と比べること）は、記録の `format` の環境（弾とリビジョン）に合わせて選んだデータの名前で行います。パッチはカードの名前を変えないので、巻き戻したデータの名前は目録の最新と同じです。仮定のシートは結ぶ記録の `format` を写しているので、同じデータで照らします。

- 照らすのは、行にある注釈だけです。無い注釈は食い違いにしません。
- 目録に無いカードの語は照らしません。
- 食い違いは知らせるもので、読むのは止めません。

読み手は生成の注釈と自由な注釈を字句のまま保ち、書き手はそれをそのまま書きます。生成の注釈を作り直すのは、目録を渡して頼んだときだけです。

## 正規形

`[kamo:canonical]`

キーの順は、この文書の各表が示す並びです。

- キーは省きません（`opening`・`end`・`result` の `hash` だけは省いてかまいません）。
- 値が無いときは、表の書き方にします。
- 並びの順は、その値を説明する所が決めます。`mulligan` の `return` は具体的な位置を昇順にし（`?`・`!` は順を問いません）、山札のカードの状態の並びは、その表が決めた順にします（`lost` は昇順、`kw` は表の順、`fused`・`granted` は起きた順）。

書き手の出力を読んで書き直すと、一字一句同じになります。読み手は空白だけの行を除き、正規形でない入力を断ります。

空行の置き方です。

- 書き手は、各 `deck` の区画と `opening` と各 `turn` の前にだけ空行を1つ置きます（仮定のシートも各 `deck` の区画の前に置きます）。
- その行に結び付いた注釈だけの行があれば、空行はその前に置きます。

行の並べ方です。

- 子の行は、属する行のすぐ後に、書いた順のまま置きます。子の行の生成の注釈も、その行の語に付きます。
- デッキの `card` の行は書いた順に保ち、並べ替えません。

## 見出し

`[kamo:header]`

記録の見出しは、次の行をこの順で、この数だけ持ちます。

| 行 | 位置の引数 | キー（この順） | 備考 |
| --- | --- | --- | --- |
| `kamo` | 文法の版、`record`、`full` か `observed` | なし | 1行目。版が違えば断る |
| `format` | 形式の語 | `environment`（`<弾>.<リビジョン>`）、`limits`（数。`unlimited` だけ） | 仮定のシートも同じ |
| `seat` | 席 | `player`（文字列）、`agent`（名前の語）、`class`（クラスの語か `?`・`!`） | `first`・`second` の順に2行。`class` は表の下で説明 |
| `viewpoint` | 席か `none` | なし | 記録をどの席から見て書いたか。値の意味は表の下で説明 |
| `hand` | なし | `first`・`second`（`visible` か `hidden`） | 始めから見える手札 |
| `deck` … `end-deck` | 席 | `source`（`observed`・`declared`・`unknown`。仮定のシートは `assumed`） | 席ごとに1つ、`first`・`second` の順 |
| `from` | なし | `record`（ハッシュ）、`step`（数） | 再現できる記録だけ |

`seat` の行の `class` は、席のリーダーのクラスです。`?`・`!` は観測の記録だけで使います（再現できる記録はいつも具体的なクラスです）。

`viewpoint` の値の意味は次のとおりです。

- 席：そのプレイヤーが自分の対局を記録したものです。
- `none`：観戦か、どの席にも立たずに書いたものです。書き手は、両者の手札を見て書く再現できる記録にはいつも `none` を書きます。読み手はこれを確かめません。

`from` は、記録のファイルから始めた対局だけが持ちます。元の記録のハッシュと、元の記録と共有する指し手の行の数（選択の行も数えます）を持ち、再生には使いません。分岐点より前の盤面へ戻して続けた記録では、この数は戻した先の盤面までの行の数になります。

## デッキ

`[kamo:deck]`

デッキの区画と `.damo` の中身は、クラスを除いて同じ行の並びを持ちます。

- 区画は `deck <席> source:<出どころ>` で始まり、`end-deck` だけの行で終わります。`source` が `unknown` の区画は中身を持ちません。
- 中身は `deck-name`（任意）、`card` の並びです。この順で、`deck-name` は1つまでです。
- `deck-name` の引数は文字列です。
- `card` の引数はカードIDの数です。キーは `count`（数）だけです。
- デッキのクラスは、席の見出しの `class` が持ちます [kamo:header]。区画の中の `class` は、`format` と同じく断ります。デッキの性質のうち区画に置けないもの（`format`・`class`）は、記録では見出しが正です。二重に持たないので、食い違いの検査もしません。
- `.damo` は `damo <文法の版>` の1行の後に、任意で `format` の行を1つ置き、続けて `deck-name`（任意）、`class`、`card` の並びを置きます。`end-deck` は置きません。
- `.damo` の `class` の引数は、クラスの名前の語（`forest`・`sword`・`rune`・`dragon`・`abyss`・`haven`・`portal`）です。省けません。`neutral` は断ります。
- `.damo` から対局を始めるときは、その `class` を記録の席の `class` に写します。

`format` の形は `format <形式の語> environment:<弾>.<リビジョン>` です。

- 形式の語は `rotation`（第N弾環境）・`unlimited`・`infinity` の3つです。
- `environment` の値は、弾の番号・`.`・リビジョン（連番）を続けます。例：`environment:10.3`。弾の番号は0〜99、リビジョンは0〜255で、外は断ります。
- `unlimited` だけ `limits:<一覧の連番>` を続けます。
- `environment` は省きません。
- 知らない形式の語・知らないキー・欠けたキー・`unlimited` でない形式に書いた `limits` は断ります。

デッキの `format` が表すものは次のとおりです。

- 形式の語：目当ての形式
- `environment`・`limits`：組んだときの環境・一覧の連番

この2つの値で、組んだときのパッチの状態（カードの数値と、禁止・制限の一覧）を指します。記録の見出しの `format` は対局した形式のままで、この読みを使いません。

`.damo` に `format` の行が無いときは、最新のアンリミテッド（最新の環境と一覧の連番）を指すものとして扱います。

デッキの検査で使うカードの範囲は、次のとおりです。

- 対局を伴わない検査（デッキのファイルだけを確かめるとき）は、`format` の形式のカードの使える範囲で行います [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。行が無ければ最新のアンリミテッドで行います。
- 対局の形式が決まっているときは、デッキをその形式のカードの使える範囲で検査します。`format` は検査に使いません。

記録の区画には `format` を置きません。記録の形式は見出しの `format` の行が正なので、区画の中の `format` は断ります。見出しの `version` の行は知らない行です。

## 記録の種類

`[kamo:kind]`

記録の種類は、1行目の `record` の後の語で決まります。読み手は、種類ごとに許す行とキーを確かめます。

**再現できる記録（`full`）。**

- `opening`・`mulligan`・`turn`・指し手の行の下に値の行を持ち、出来事の行を持ちません。
- `hash` を持てるのは `opening`・`end`・`result` だけで、ほかの指し手の行は持ちません。
- `opening`・`end`・`result` の `hash` は省いてかまいません。省いた区切りは再生が照らしません（食い違いにも一致にも数えません）。
- 位置とカードの値に `?`・`!` を持ちません。席の `class` も具体的なクラスだけを持ちます。
- `mulligan` は `return` を使い、`count` を使いません。`return` の位置も具体的な値だけです。

再現できる記録を再生するとき、値の行が盤面の候補に無いときと、指し手が合法でないときは、そこで止まります。次の違いは、知らせて続けます。

- `id` が、その時点の盤面のカードと違う。
- 席の印が、その指し手を判断した席と違う（印の無い行は照らしません）。
- `hash` が、再生した盤面のハッシュと違う。

**観測の記録（`observed`）。**

- `opening`・`mulligan`・`turn`・指し手の行・`result` の下に出来事の行を持ち、値の行を持ちません。
- `opening` にも `end` にも `result` にも `hash` を持ちません。
- 位置とカードの値に `?`・`!` を使ってかまいません。席の `class` も `?`（見えない）・`!`（見えたはずだが読めなかった）を使ってかまいません。
- `from` を持ちません。

観測の記録では、`hand` の見え方が `mulligan`・`dealt`・`returned` の形を決めます。

| 行 | 見える席 | 見えない席 |
| --- | --- | --- |
| `mulligan` | `return` を使う | `count` を使う |
| `dealt` | `pos` と `id` を使う | `count` を使う |
| `returned` | 置ける | 置けない |

種類に合わない行かキーは断ります。

## 本体の行

`[kamo:rows]`

本体の字下げの無い行の説明です。

`hash` を持つ行は、次のように決まっています。

- 再現できる記録の指し手の行では、`end` だけが `hash` を持ちます（`hash` を持つのは、ほかに `opening` と `result`）。ほかの指し手の行が `hash` を持てば断ります。
- `opening`・`end`・`result` の `hash` は省いてかまいません [kamo:hash]。

行を置く場所は、次のように決まっています。

- `opening` は本体の先頭に1つだけです。
- 再現できる記録の `turn` は指し手の行の直後だけに置き、ほかの場所にあれば正規形ではありません（値の行はすべて `opening`・`mulligan`・指し手か、その直後の `turn` の下になります）。
- 観測の記録は見逃した指し手を書かないので、`opening` の直後の `turn` も、続く `turn` も置けます。

| 行 | 引数とキー（この順） | 表すもの |
| --- | --- | --- |
| `opening` | `hash`（再現できる記録だけ） | マリガンの区画の始まり（指し手ではない） |
| `mulligan` | 席、`return`（位置の並び。空は `-`。観測の記録は `?`・`!` もよい）か `count`（数） | マリガン |
| `turn` | 数（席のプレイヤーの、自分の何ターン目か。1から）、席 | ターンの始まり（指し手ではない） |
| `play` | `hand`（位置）、`id`（カードの値） | 手札からカードをプレイする |
| `attack` | `unit`（位置）、`id`（カードの値）、`target:leader` か `target:<位置> target-id:<カードの値>` | フォロワーで攻撃する |
| `evolve`・`super-evolve`・`engage` | `unit`（位置）、`id`（カードの値） | 進化・超進化・起動する |
| `fuse` | `hand`（位置）、`id`（カードの値） | 融合する |
| `choose` | `enemy`・`ally`・`hand` のどれか（位置）と `id`（カードの値）、`mode`（数）、`enemy-leader`、`done` のどれか | 選択肢を選ぶ |
| `arm-extra-pp` | なし | 追加のPPを構える |
| `end` | `hash`（再現できる記録だけ） | ターンを終える |

`mulligan` の `return` の位置は、最初の手札の枚数までを受けます。位置は昇順で、同じ位置を2度書けません。範囲を外れたら断ります。

それぞれの `hash` がどの盤面を指すかは、次のとおりです。

- `opening` の `hash` は、初手を引いた後の盤面の文字列のハッシュです [kamo:hash]。
- `end` の `hash` は、そのターンを終えた後の盤面（ターンの終わりの処理と、次のターンの始まりのドロー・誘発まで進んだ盤面）のハッシュです。次の `turn` の行の下の値の行はこの盤面に含まれます（行としては `end` の後ろに書きます）。そのため、`end` の `hash` を照らすときは、続く `turn` の値を与えて流した後の盤面と比べます。
- `result` の `hash` は記録の最後の盤面で、ターンの始まりのドローで決着した局は、`turn` の行とその下の `drew … deck-out:…` を流した後の盤面です。

`opening`・`end`・`result` の `hash` を省いた区切りは、再生が照らしません（食い違いにも一致にも数えません）。

席の印の置き方です。

- `mulligan` を除く指し手の行の頭には、任意で席の印 `^`（先攻）か `v`（後攻）を置けます（`mulligan` は席を引数に持ちます）。
- 印は、ターンの持ち主と違う席が判断する行にだけ付けます。
- `turn` の行より後で、印の席がそのターンの席と同じなら断ります。

## 値の行

`[kamo:values]`

値の行は、再現できる記録だけが、字下げの無い行の下に持ちます。ランダムに決まった値を、起きた順に書きます。

| 値 | 行 | 例 |
| --- | --- | --- |
| 山札のカード（引いた） | `drew <席> id:<カード>`。初手だけは `dealt <席> pos:<位置> id:<カード>`。状態があれば `id` の直後に `state:{…}` | `drew first id:11111140` |
| 山札のカード（引く以外） | `random deck <席> id:<カード>`。状態があれば `id` の直後に `state:{…}` | `random deck second id:11112110` |
| 山札切れ | `drew <席> deck-out:<語>` | `drew first deck-out:reaper` |
| カード | `random card id:<カード>` | `random card id:11112110` |
| 手札のカード | `random hand <席> pos:<位置> id:<カード>` | `random hand first pos:3 id:11111120` |
| 場のユニット | `random unit <席> pos:<位置> id:<カード>` | `random unit second pos:2 id:11112110` |
| リーダー | `random leader <席>` | `random leader second` |
| 選択肢 | `random choice <番号>` | `random choice 1` |
| 信仰 | `random faith <番号>` | `random faith 3` |

値の行を置ける場所は、次のとおりです。

- 値の行を持てる字下げの無い行は `opening`・`mulligan`・`turn`・指し手の行（`play` から `end` まで）です。`result` の下には置きません。
- `opening` の下は `dealt` だけ、ほかの行の下は `dealt` 以外の値だけを置きます。

記録に書く位置と番号は、すべて1から数えます。`pos`・`hand`・`unit`・`enemy`・`ally`・`target`・`return`・`mode`・`random choice`・`random faith` がこれに入ります。0は正規形ではありません。

位置の上限のうち、ゲームの決まりで変わらないものだけを、読み手が確かめます。

- `return` と `dealt` の `pos` は、最初の手札の枚数までです。
- `unit`・`enemy`・`ally`・`target`・`random unit` の `pos` は、場の枠の数までです。

上限を超えたら断ります。

次の値は、読み手では確かめません。

- `hand` と `random hand` の `pos` は、そのときの手札の枚数で上限が変わるので、読み手では確かめません。
- `mode`・`random choice`・`random faith` は、カードの文面や対局で決まるので確かめません。

盤面で変わる上限は、再生が照らして止めます。指し手の位置は合法手と、値の行の位置（`random hand` など）はその乱数の候補と照らします。

`random choice` には、文面の選択肢の番号を書きます。2回目からの選択で候補が残った選択肢だけになっても、候補の中の位置には直しません。`random faith` には、分配先の番号を書きます。

山札切れの語は `reaper`（死神のカード）か `victory`（勝利のカード）です。

`dealt` の決まりは次のとおりです。

- `dealt` の `pos` は、その席で引いた順（1から）です。読み手は、再現できる記録で `pos` がその順と合わなければ断ります。
- `dealt` は先攻の席の値をすべて並べ、続けて後攻の席の値を並べます。席を交互に並べたり、後攻の後に先攻を置いたりしたら、正規形ではありません。

値の行のカードの値にも、生成の注釈（カード名）を付けます [kamo:annotations]。

### 山札のカードの状態

山札のカードの状態は、`id` の語の直後に別の語 `state:{キー:値,…}` を置いて書きます（`drew first id:11111110 [名前] state:{boost:1}`）。

- 書けるのは値の行の `drew`・`dealt`・`random deck` だけです。ほかの行（観測の記録の出来事の `drew`・`dealt` を含む）の `state:` は、知らないキーとして断ります。
- 語の途中の `{…}`（`id:1{boost:1}`）と `#` も断ります。

`state` はほかの語と同じ `キー:値` の形です。

- `state:` の位置は `id` の直後に固定で、ほかの位置にあればキーの順が違うので断ります。
- 印刷されたままのカードは `state:` を書きません。
- `state:` の後ろが `{` で始まらない値は断ります。
- 生成の注釈（カード名）は `id` の語に付けます（`state:` の前）。

書くのは、印刷されたままの状態から変わった欄だけです。並びは下の表の順です。

- 順の違い、同じキーの重なり、既定と同じ値（`cost:0`、空の並び）、空の `state:{}` は正規形ではありません。
- 知らないキーと形の合わない値は断ります。

値の書き方は次のとおりです。

- 符号つきの数は、正なら `+` を付けます（`atk:+1`・`cost:-1`）。
- 回数とターン番号には符号を付けません。
- 並びの区切りは `/` です（欄の区切りが `,` なので）。
- 空の並びは書きません。
- `fused` は融合した順、`granted` は与えた順で、並べ替えません。
- キーワードは次の順で並べます。`ward`・`storm`・`rush`・`bane`・`drain`・`ambush`・`intimidate`・`aura`・`barrier`・`double-attack`・`cannot-attack`・`indestructible`・`triple-attack`・`ignore-ward`・`banish-on-leave`・`damage-cap-3`・`choice-lock`・`cannot-attack-without-overflow`。
- `lost` は、失った印刷された能力の番号（カードの定義の能力の並びの番号に1を足したもの）を昇順に書きます。

`fused` がある場合は、最後に融合したターンを `fused-turn` に書きます。`fused-turn` だけの記録は読めますが、`fused` だけの記録は正規形ではありません。

| キー | 意味 | 値の形 | 例 |
| --- | --- | --- | --- |
| `atk` | 手札で受けた攻撃力の変化 | 符号つきの数 | `atk:+1` |
| `life` | 手札で受けた体力の変化 | 符号つきの数 | `life:+2` |
| `deck-atk` | デッキで受けた攻撃力の変化 | 符号つきの数 | `deck-atk:+1` |
| `deck-life` | デッキで受けた体力の変化 | 符号つきの数 | `deck-life:+1` |
| `cost` | 期限の無いコストの変化 | 符号つきの数 | `cost:-1` |
| `cost-until-first` | 先攻のターン終了時に切れるコストの変化 | 符号つきの数 | `cost-until-first:-1` |
| `cost-until-second` | 後攻のターン終了時に切れるコストの変化 | 符号つきの数 | `cost-until-second:+1` |
| `deck-halve` | デッキでコストを半分にした回数 | 回数 | `deck-halve:1` |
| `deck-cost` | 半分にした後に足すデッキでのコストの変化 | 符号つきの数 | `deck-cost:-2` |
| `lost` | 失った印刷された能力 | 能力の番号の並び（1から、昇順） | `lost:2` |
| `evolves-seen` | 手札にある間に自分のフォロワーが進化した回数 | 回数 | `evolves-seen:3` |
| `boost` | スペルブーストの回数 | 回数 | `boost:1` |
| `x` | 【スペルブースト時】の能力によるXの増加分 | 回数 | `x:1` |
| `fused` | 融合したカード | カードIDの並び（融合した順） | `fused:10111110/10111120` |
| `granted` | 与えられたテキスト | `カードID.能力の番号`（1から）の並び（与えた順） | `granted:10272310.1` |
| `kw` | 与えられたキーワード | キーワードの語の並び（上の順） | `kw:ward/rush` |
| `fused-turn` | 最後に融合したターン | 通しのターン番号 | `fused-turn:7` |

## 出来事の行

`[kamo:events]`

本体の出来事の行の説明です。出来事の行は、観測の記録だけが、字下げの無い行の下に持ちます。

| 行 | 引数とキー（この順） | 備考 |
| --- | --- | --- |
| `dealt` | 席、`pos`（位置）と `id`（カードの値）か `count`（数） | 初手。見えない席は枚数だけ |
| `returned` | 席、`id`（カードの値） | マリガンで戻したカード（見える席だけ） |
| `drew` | 席、`id`（カードの値） | ドロー |
| `revealed`・`entered`・`destroyed`・`banished`・`transformed` | 席、`id`（カードの値）、`via:screen` か `via:log` | 種類はこの5つ。ほかの種類は知らない行として断る |
| `gap` | なし | 判断や出来事を見逃した所 |

出来事の行は、それを起こした字下げの無い行の下に、見えた順で置きます。

- 初手は `opening` の下
- マリガンは `mulligan` の下
- ターンの始まりは `turn` の下
- ターンの終わりは `end` の下
- 指し手は、その指し手の行の下

`dealt` は `opening` の下だけ、`returned` は `mulligan` の下だけに置けます。`result` の下にも置けません。ほかの行の下では正規形ではありません。

対戦のログから後で分かった事実は、`via:log` を付けます。

- どの指し手で起きたか分からなければ、そのターンの `end` の下に置きます。
- ターンも分からなければ、`result` の下に置きます（`result` が子の行を持てるのは観測の記録だけです）。

`gap` は、そこで記録が欠けていることを表します。`gap` の無い区間も、見たものが全部とは限りません（画面に出たのを見逃した事実はありえます）。読む側は、書かれていないものを起きなかったと決めません。

## 仮定のシート

`[kamo:guess]`

仮定のシートは、次の行をこの順で持ちます。

| 行 | 位置の引数 | キー（この順） | 備考 |
| --- | --- | --- | --- |
| `kamo` | 文法の版、`guess` | なし | 1行目 |
| `format` | 形式の語 | `environment`・`limits`（`unlimited` だけ） | 結ぶ記録と同じ値を写す。注釈の照らしに使う |
| `record` | 結ぶ記録のハッシュ | なし | 記録のハッシュ [kamo:hash] |
| `deck` … `end-deck` | 席 | `source` | `source:assumed` だけ。1つか2つで、席は `first`・`second` の順 |

仮定のシートは、記録に当てた隠れた値を持ちます。`record` のハッシュで記録に結びます。

## 最後の行

`[kamo:result]`

最後の行は `result` です。引数は `first-wins`・`second-wins`・`draw`・`unfinished`・`unknown` のどれかです。

`unfinished` は記録が途中で切れたこと、`unknown` は結果が分からないことを表します。

再現できる記録は、キー `hash` に記録の最後の盤面の文字列のハッシュを持ちます（`result first-wins hash:…`。省いてかまいません）。

- リーダーが倒れてターンの途中で終わった局はそのターンに `end` が無いので、`result` の `hash` が決着のターンの盤面を示します。
- `unfinished` でも最後の盤面を持ちます。
- ターンの始まりのドローで決着した局は、`turn` の行とその下の `drew … deck-out:…` の後の盤面が最後になります。

## ハッシュ

`[kamo:hash]`

ハッシュは、文字列のFNV-1a 64です。対象の文字列は、記録の文字列と盤面の文字列の2つです。書き方は小文字の16進16桁です。

記録のハッシュは、生成の注釈と自由な注釈と空白だけの行を除いた、記録の正規形の文字列から求めます。`from` の `record` と仮定のシートの `record` がこれです。記録の正規形の文字列は、見出し・区画・本体・`result` の行と、字下げした行を、注釈を除いてLFでつなぎ、最後にLFを置いたものです。空行は入れません。

盤面のハッシュは、盤面の文字列から求めます。`opening`・`end`・`result` の `hash` がこれです。`opening`・`end`・`result` の `hash` は、人が手で直した記録のために省いてよく、省いた区切りは再生が照らしません。

`opening`・`end`・`result` の `hash` は、記録を流し直して、その時点の盤面の文字列から書き直せます。

- 書き直しは `hash` の値と無かった `hash` のキーだけを変え、指し手と値の行・注釈・ほかの行を変えません。
- 読み手は正規形しか読まないので、変わりうるのは空白だけの行で、書き手の置き方に揃います [kamo:canonical]。

記録のハッシュと盤面の文字列の求め方を変えるのは、解釈の破壊的変更として `.kamo` の文法の版で扱います。最初のリリースの前は版1のままです。再生が対応する版より古い版の記録を読むときは、`hash` を照らしません。

盤面の文字列では、値が0の欄や値の無い欄を省きます。最初のリリースの後に欄を足しても、その欄を使わない盤面の文字列とハッシュは変わりません。このような追加は求め方の変更に数えず、版を上げません。既存の盤面で省けない欄を足すときや、既存の欄の名前や書き方を変えるときは、求め方の変更です。

### 盤面の文字列

盤面の文字列は、盤面の物を1行ずつ書いた文字列です。内部の連番を含まないので、シムが番号の振り方を変えても変わらず、人が差分で読めます。この文字列はシムの盤面に依存するので、盤面を持たない第三者が自分で計算できる形にはなりません。第三者は、`hash` を不透明な値として扱います。

値が次のいずれかに当たるときは、語を省きます。欄ごとの例外はありません。

| 書かない値 | 例 |
| --- | --- |
| 数の0 | `cemetery:0`・`atk:0`・`life:0`・`enhance:0` |
| 偽 | `extra-pp:false` |
| 空の並び | `leader-marks:-`・`banished:-`・`picked:-`・`held:-` |
| 値が無い | `countdown:none`・`played-as:none`・`copy-source:none`・`target:none`・`max-cost:none` |
| 何も起きていないことを表す `none` | `evolution:none`・`board-loss:none` |

- 値の有無を区別する欄は、値が無いときだけ省きます。値が0や空の並びでも書きます。例えば、カウントダウンが0なら `countdown:0`、タイプを持たないアミュレットだけをアクトした場合は `engaged-amulets-this-turn:-` と書きます。
- 名前を持つ値は、初期値でも書きます（`kind:follower`・`deck-bottom:reaper`・`phase:`・枠の `filter:`・素材の `kind:any`・`class:any`）。
- 位置と番号（`unit:1`・`hand:1`・`slot:1`・`crest:1`・`faith:1`）は必ず書きます。
- 語が1つも残らない行は、空行を残さずに省きます。
- 中身の無い区画（`hand`・`board`・`deck`・`leader-area`）は、見出しの行も書きません。`player` の行は必ず書きます。

入れる欄と入れない欄は、次のとおりです。

- 入れる欄：盤面のプレイヤー・`phase`・`turn`・`pending`、プレイヤーの欄すべて、場のユニットの欄すべて、山札のカードの `card` と `state`、山札のカードの状態の欄すべて、クレスト・信仰・リーダーエリアの欄すべて。
- 入れない欄：個体そのものを指すID、内部の連番、乱数の状態・与えた値の列・記録と経過、記録のまとまり。

処理待ちは、この文字列を書く時点で空なので入れません。

山札は順の無い集まりです。カードをカードIDと `state:{…}` の文字列の昇順に並べます。状態は記録の `state:{…}` と同じ書き手で書き、印刷されたままの状態は書きません [kamo:values]。手札・場・リーダーエリアの並びは、持っている並びのまま書きます。破壊したフォロワーの一覧のような、ほかの並びも持っている並びのまま書きます。

個体を指す欄は、番号の代わりにその時点の場所で書きます。`hand:<席>.<位置>`・`unit:<席>.<位置>`・`crest:<席>.<位置>` で、位置は1からです。選んでいる途中の起動と選択も同じ書き方にします。

- その時点の場所で書けない個体（順を持たない山札の個体や、もう盤面に無い個体）は `gone` です。
- どの個体も指さない欄は省きます。
- 手札のカードのコピーは `hand-copy` です。

行は空白1つで区切った語の並びで、語は `キー:値` か行の名前の語です。先頭は `board-text` です。続いて `turn:` と `phase:` を書きます。`phase:` の値は `mulligan`・`main`・`choosing` のどれかで、次の語にその局面の席（`first`・`second`）を書きます（`phase:main first`）。決着した盤面は `phase:over` で、次の語に結果（`first-wins`・`second-wins`・`draw`）を書きます。席ごとには、次のものを書きます。

- `player` の行
- 値の行（`life`・`max-life`・`max-pp`・`pp`・`ep`・`sep`・`deck-cost-halvings`・`cemetery`・`cards-sent-to-cemetery`・`turns-taken`・`leader-marks`・`leader-marks-until-first`・`leader-marks-until-second`・`leader-damage-taken-bonus`・`followers-entered`・`battle-evolves`・`played-original-costs`・`combo`・`cards-created`）。値は数のほか、`leader-marks` の3つは印の並び、`played-original-costs` はコストの並び。
- 真偽の行（deck-bottom だけは真偽ではなく、デッキの下のカードの語）
- `hand`・`board`・`deck`・`leader-area` の区画
- 一覧の行

キーは、欄の名前の `_` を `-` にしたものです。

`engaged-amulets-this-turn` は、このターンにアクトしたアミュレットのタイプの和です。アクトしていなければ書きません。タイプを持たないアミュレットだけをアクトした場合は `-` と書きます。和が空でなければ、公式のタイプID（ビット番号）を `/` で区切って並べます。

場のユニットは `unit:<位置>` のあとに欄を書きます。

場のユニット、手札・デッキのカードの `state`、リーダーの印では、値の名前に `-until-first` または `-until-second` を付けて期限の席を表します。永続の欄に続けて、先攻・後攻それぞれのターン終了時に切れる分だけを書きます。期限のターン番号は書きません。古い語（`temp-atk`・`temp-keywords`・`opp-turn-keywords`・`opp-turn-until`・`turn-cost`・`opp-turn-cost`・`opp-turn-cost-until`・`leader-shielded-until`・`leader-barrier`）は書きません。

| 語 | 意味 | 値の形 | 例 |
| --- | --- | --- | --- |
| `atk` | 永続の攻撃力（印刷の値と期限なしの変化） | 整数（負は `-`、正は符号なし） | `atk:1` |
| `atk-until-first` | 先攻のターン終了時に切れる攻撃力の変化 | 符号つきの整数（0なら書かない） | `atk-until-first:+1` |
| `atk-until-second` | 後攻のターン終了時に切れる攻撃力の変化 | 符号つきの整数（0なら書かない） | `atk-until-second:-2` |
| `keywords` | 永続のキーワード（印刷の印と期限なしの付与） | キーワードの並び | `keywords:ward` |
| `keywords-until-first` | 先攻のターン終了時に切れるキーワード | キーワードの並び（空なら書かない） | `keywords-until-first:rush` |
| `keywords-until-second` | 後攻のターン終了時に切れるキーワード | キーワードの並び（空なら書かない） | `keywords-until-second:storm` |
| `leader-marks` | 永続のリーダーの印 | `barrier`・`damage-cap-0` の並び（空なら書かない） | `leader-marks:barrier` |
| `leader-marks-until-first` | 先攻のターン終了時に切れるリーダーの印 | `barrier`・`damage-cap-0` の並び（空なら書かない） | `leader-marks-until-first:damage-cap-0` |
| `leader-marks-until-second` | 後攻のターン終了時に切れるリーダーの印 | `barrier`・`damage-cap-0` の並び（空なら書かない） | `leader-marks-until-second:damage-cap-0` |

例：`atk:1 atk-until-first:+1 keywords:ward keywords-until-first:rush keywords-until-second:storm`。

リーダーの印は `barrier`（【バリア】）、`damage-cap-0`（受ける1以上のダメージを0にする）の順に書きます。プレイヤーの行の `deck-bottom` には `reaper`（死神のカード）か `victory`（勝利のカード）を書きます [rule:zones.deck-out]。

- `keywords`・`leader-marks`・`granted`・`held` のように並びを持つ欄は `/` で区切ります。
- 場のユニットの `held` は、まだ持っている印刷された能力の番号（1から、昇順）の並びです。何も失っていなければ、全部の番号を書きます。能力の無いカードと、全部失ったユニットでは空なので書きません。手札とデッキのカードでは、失った能力の番号を `state:{…}` の `lost` に書きます [kamo:values]。

信仰の行の `granted` には、テキストと書き換えを付与された順に書きます。区切りは `/` です。テキストは `カードID.能力の番号`（番号は1から）、書き換えは `mode-count-plus.<n>`（選ぶ【モード】の数に `<n>` を足す）です（例：`granted:10624120.3/mode-count-plus.1`）。

場のユニットの `tribes` は、印刷されたタイプと付与されたタイプの和です。タイプは公式のタイプID（ビット番号）、コストの集合はコストの値、キーワードは `state:{…}` と同じ語で書きます。

例（カードIDは架空の値）：

```text
board-text
turn:3 phase:main first
player first
life:17 max-life:20 max-pp:5 pp:3 ep:1 sep:2 cemetery:2 cards-sent-to-cemetery:3 turns-taken:4 leader-marks:barrier leader-marks-until-second:damage-cap-0 leader-damage-taken-bonus:1 followers-entered:5 battle-evolves:2 played-original-costs:1/4 combo:3 cards-created:4
extra-pp-armed:true evolved-this-turn:true attacked-leader-last-turn:true deck-bottom:victory follower-attacked-this-turn:true leader-damaged-this-turn:true
hand first
hand:1 card:11111110
hand:2 card:11111120 state:{atk:+1}
board first
unit:1 card:11111130 kind:follower atk:1 atk-until-first:+1 life:1 max-life:3 keywords:ward keywords-until-first:rush keywords-until-second:storm evolution:evolved entered-turn:2 attacks:1 countdown:2 fused-kinds:1 engage-used:true seq-step:1 options-used:2 granted:11111110.1 held:1 hand-granted:1 board-loss:last-words copy-source:hand:first.1 fused-public:true tribes:6
deck first
card:11111120 state:{cost:-1}
card:11111130
leader-area first
faith:1 card:11111120 value:3 granted:mode-count-plus.1/11111110.2/mode-count-plus.1
crest:1 card:11111130 countdown:1 once-used:true seq-step:3 options-used:2
banished:11111130
entered-by-card:11111130.2/11111110.1
artifacts-entered:11111130
destroyed-followers:11111110/11111130
destroyed-followers-this-turn:11111120
destroyed-amulets:11111130
engaged-amulets-this-turn:8
player second
life:20 max-life:20 ep:2 sep:2
extra-pp:true deck-bottom:reaper
deck second
card:11111110
```

選んでいる途中（`pending`）は、`pending` の行の後に次の行を書きます。

- `before` の行（成立の直前の帳簿の写し）
- `activation:play`・`activation:evolve`・`activation:engage`・`activation:fuse` の行
- プレイするカードの行
- 選択の枠の行

`before` の行は `before`、席、`pp`・`extra-pp`・`extra-pp-armed`・`combo`・`ep`・`sep`・`evolved-this-turn`・`hand-len`（手札の枚数）をこの順に持ちます。行動するユニットがあるときは、続けて `target`（`unit:<席>.<位置>` の形）、`evolution`・`atk`・`atk-until-first`・`atk-until-second`・`life`・`max-life`・`engage-used` を書きます。攻撃力の3語は、場のユニットの行と同じく永続の分と期限の席ごとの分です。行動するユニットが無いときは、`target` 以降の語を省きます。

枠は `slot:<番号>` のあとに `ability`（1から）・`filter`・`count`・`picked`・`picked-leader`・`modes` を書きます。`filter` が値を持つときは `life:`・`atk:`・`card:`・`tribes:`・`max-cost:`・`cost:`・`keywords:`・`kind:`・`class:`・`names:`・`modes:` を続けます。

確定時に積む記録（プレイ・進化による手札の `Mutate`・選択の `Pick`・融合）は、盤面の状態ではないので書きません。

```text
pending
before first pp:3 extra-pp-armed:true combo:3 ep:1 sep:2 evolved-this-turn:true hand-len:2
activation:play played-as:11111120
card:11111110 state:{boost:2}
slot:1 ability:2 filter:enemy-follower-life-at-most life:3 count:1 picked:unit:first.1 modes:1/2
```

盤面の文字列のFNV-1a 64を、`hash` に小文字の16進16桁で書きます。FNV-1a 64の offset basis は `0xcbf29ce484222325`、prime は `0x100000001b3` です。

## 例

`[kamo:examples]`

ファイルの形の例です。カード名とカードIDは架空の値で、実際のカードを指しません。

記録（再現できる）：

```kamo
kamo 1 record full
format rotation environment:10.3
seat first player:"mokou" agent:human class:sword
seat second player:"apollo" agent:mcts class:dragon
viewpoint none
hand first:visible second:visible

deck first source:observed
deck-name "星を数える軸"
card 11111110 [星読みの見習い] count:3
card 11111120 [月影の番人] count:2
end-deck

deck second source:observed
card 11112110 [月影の番人] count:3
end-deck

opening hash:0000000000000001
  dealt first pos:1 id:11111110 [星読みの見習い]
  dealt first pos:2 id:11111120 [月影の番人]
  dealt first pos:3 id:11111130 [ひなぎくの盾]
  dealt first pos:4 id:11111110 [星読みの見習い]
  dealt second pos:1 id:11112110 [月影の番人]
  dealt second pos:2 id:11112110 [月影の番人]
  dealt second pos:3 id:11112110 [月影の番人]
  dealt second pos:4 id:11112110 [月影の番人]
mulligan first return:1,3
  drew first id:11111150 [見本の灯]
  drew first id:11111110 [星読みの見習い]
mulligan second return:-

turn 1 first [mokou]
  drew first id:11111140
play hand:4 id:11111110 [星読みの見習い]
  random unit second pos:2 id:11112110 [月影の番人]
  random leader second
choose enemy:3 id:11112110
attack unit:2 id:11111110 target:leader
end hash:0000000000000015

turn 1 second [apollo]
  drew second id:11112120
play hand:1 id:11112110 [月影の番人]
  random card id:11111140
  random hand second pos:1 id:11112110
  random deck first id:11111110 [星読みの見習い] state:{boost:1}
  random choice 1
  random faith 3
  drew first id:11111150
  drew second deck-out:reaper
end hash:0000000000000017
result first-wins hash:0000000000000017
```

記録（観測）：

```kamo
kamo 1 record observed
format rotation environment:10.3
seat first player:"mokou" agent:human class:sword
seat second player:"apollo" agent:unknown class:?
viewpoint first
hand first:visible second:hidden

deck first source:declared
card 11111110 [星読みの見習い] count:3
end-deck

deck second source:unknown
end-deck

opening
  dealt first pos:1 id:11111110 [星読みの見習い]
  dealt first pos:2 id:11111120 [月影の番人]
  dealt first pos:3 id:11111130 [ひなぎくの盾]
  dealt first pos:4 id:?
  dealt second count:4
mulligan first return:1,3
  returned first id:11111110 [星読みの見習い]
  returned first id:11111130 [ひなぎくの盾]
  drew first id:11111140
  drew first id:11111150
mulligan second count:1

turn 1 first [mokou]
  drew first id:11111160
play hand:4 id:11111110 [星読みの見習い]
end

turn 1 second [apollo]
  drew second id:?
play hand:? id:11112110 [月影の番人]
  gap
end
  destroyed first id:11111120 via:log
result unknown
  entered second id:? via:log
```

デッキ（`.damo`）：

```damo
damo 1
format rotation environment:10.3
deck-name "星を数える軸"
class sword
card 11111110 [星読みの見習い] count:3
card 11112110 [月影の番人] count:2
```

仮定のシート：

```kamo
kamo 1 guess
format rotation environment:10.3
record 0123456789abcdef

deck second source:assumed
card 11112110 [月影の番人] count:3
end-deck
```
