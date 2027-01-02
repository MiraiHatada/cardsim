# crate の依存の図

このファイルは `pnpm ward crate-graph` が作る。手で直さない。
`pnpm ward check` の `crate-graph` が `--check` で古さを見る。直すのは `pnpm ward crate-graph`。

ルートのワークスペースの crate を段に分ける。段は依存の高さで、通常の依存は下の段だけを向く。道具は段の外に置く。図は製品・画面の中・道具の3つで、図の中の名前は `cardsim-` を省く。表と検査の文は正式な名前で書く。性質（shell・スレッドを使う・純粋）は段と別の軸で、図では色で分ける。製品の図は通常の依存を描き、ほかの道でも届く矢印（段を飛ばして直に読む所。消すかを判断する材料）は細い灰色の破線にする。土台は下に何も持たず、どこから読んでもよい段なので、土台への矢印は描かない（crate ごとの表にはある）。

画面（`cardsim-gui` と `cardsim-gui-*`）は、1つの入口をいくつもの crate に分けたもので、中だけの段を持つ。段の表と製品の図では1つの `cardsim-gui` にまとめる。

## 段の表

| 段 | crate | 共通すること |
| --- | --- | --- |
| 入口 | `cardsim-gui`・`cardsim-eye` | 入力装置（画面）。bin を持つ crate はこの段にだけいて、ほかの crate はこれらを通常の依存で読まない |
| 窓口 | `cardsim-app`・`cardsim-vision` | 入力装置ごとに1つ。その入口が読む窓口（`cardsim-app` は画面に隠れた情報を渡さない） |
| サービス | `cardsim-fetch`・`cardsim-files`・`cardsim-eye-port`・`cardsim-store`・`cardsim-arena` | アプリケーションサービス。サイト・DB・ファイル・目のプロセス・対局を回す |
| 対局者 | `cardsim-eumenides` | エージェント（時刻・スレッドを使い、I/Oを行わない） |
| 組み合わせ | `cardsim-deckcheck`・`cardsim-describe`・`cardsim-drift`・`cardsim-record`・`cardsim-raw` | 素材を組み合わせて答えか別の形を作る |
| 素材 | `cardsim-cards`・`cardsim-data`・`cardsim-kamo`・`cardsim-belief`・`cardsim-solve`・`cardsim-encode` | core と値だけを読み、それぞれ1つのことを知る |
| 値 | `cardsim-loadout`・`cardsim-nerve` | 対局に持ち込む値と、プロセスの間で受け渡す値 |
| 土台 | `cardsim-core`・`cardsim-cv`・`cardsim-locale` | 下に何も持たない |

## 段をまたぐ3つの約束

- 矢印は下の段だけを向く。同じ段で横に依存したくなったら、新しい段が要る。
- 概念の置き場は1つ。同じ数の組を2つの型で持ちたくなったら、値の段に下ろす。
- 純粋なものは使い手の数でなく性質で置き、shell に置かない。

## 入口の原則

bin を持つのは入口だけ。入口は入力装置ごとに1つの窓口を読み、窓口どうしは呼び合わない。

## 画面の中の段

画面の crate は、画面の中では下の段だけを、画面の外では `cardsim-app` だけを読む。画面の crate を読むのは画面の crate だけ。

| 段 | crate | 共通すること |
| --- | --- | --- |
| 入口 | `cardsim-gui` | 引数を読み、画面を枠に登録する。bin を持つ |
| 画面 | `cardsim-gui-play`・`cardsim-gui-records` | 左の一覧の行1つにつき1つ。ほかの画面を知らない |
| 枠 | `cardsim-gui-frame` | ウィンドウ・メニュー・左の一覧と、画面が共有する状態。どの画面も知らない |
| 盤面 | `cardsim-gui-board` | 渡された1枚の盤面を描き、押された場所を返す。共有する状態も対局の決まりも知らない |
| 部品 | `cardsim-gui-parts` | 色・絵・札など、どの画面も使う見た目。状態を持つビューを知らない |
| 再生 | `cardsim-gui-playback` | いつ、どの盤面と、どの動きを出すかを決める。gpuiも時刻も知らない |

## crate ごとの表

| ディレクトリ | 区分 | 性質 | 種類 | bin | examples | 直接の内部依存（`dev`・`build` は印） |
| --- | --- | --- | --- | --- | --- | --- |
| `crates/app` | 窓口 | shell | lib | — | — | cardsim-cards, cardsim-core, cardsim-data, cardsim-deckcheck, cardsim-describe, cardsim-drift, cardsim-eumenides, cardsim-eye-port, cardsim-files, cardsim-kamo, cardsim-loadout, cardsim-locale, cardsim-nerve, cardsim-record, cardsim-solve, cardsim-store, cardsim-testcards(dev) |
| `crates/arena` | サービス | スレッドを使う | lib | — | — | cardsim-core, cardsim-eumenides, cardsim-loadout, cardsim-record, cardsim-testcards(dev) |
| `crates/belief` | 素材 | 純粋 | lib | — | — | cardsim-core |
| `crates/cards` | 素材 | 純粋 | lib | — | — | cardsim-core, cardsim-loadout, cardsim-belief(dev), cardsim-data(dev), cardsim-files(dev), cardsim-raw(dev) |
| `crates/core` | 土台 | 純粋 | lib | — | — | — |
| `crates/cv` | 土台 | 純粋 | lib | — | — | — |
| `crates/data` | 素材 | 純粋 | lib | — | — | cardsim-core |
| `crates/deckcheck` | 組み合わせ | 純粋 | lib | — | — | cardsim-cards, cardsim-core, cardsim-loadout, cardsim-kamo(dev), cardsim-testcards(dev) |
| `crates/describe` | 組み合わせ | 純粋 | lib | — | — | cardsim-core, cardsim-data, cardsim-locale, cardsim-testcards(dev) |
| `crates/drift` | 組み合わせ | 純粋 | lib | — | — | cardsim-cards, cardsim-core, cardsim-data, cardsim-loadout, cardsim-files(dev), cardsim-testcards(dev) |
| `crates/encode` | 素材 | 純粋 | lib | — | — | cardsim-core, cardsim-belief(dev) |
| `crates/eumenides` | 対局者 | スレッドを使う | lib | — | — | cardsim-belief, cardsim-core, cardsim-encode |
| `crates/eye` | 入口 | shell | lib+bin | `cardsim-eye` | `window` | cardsim-vision, cardsim-eye-port(dev), cardsim-nerve(dev) |
| `crates/eye-port` | サービス | shell | lib | — | — | cardsim-nerve |
| `crates/fetch` | サービス | shell | lib | — | `fetch-cards`, `fetch-faq` | cardsim-core, cardsim-data, cardsim-raw, cardsim-files(dev), cardsim-mock-site(dev) |
| `crates/files` | サービス | shell | lib | — | `card` | cardsim-data, cardsim-kamo, cardsim-raw, cardsim-core(dev) |
| `crates/gui` | 画面（入口） | shell | bin | `cardsim-gui`, `gui-ctl` | — | cardsim-app, cardsim-gui-frame, cardsim-gui-play, cardsim-gui-records, cardsim-core(dev), cardsim-eumenides(dev), cardsim-files(dev), cardsim-gui-board(dev), cardsim-gui-parts(dev), cardsim-kamo(dev), cardsim-raw(dev), cardsim-testcards(dev) |
| `crates/gui-board` | 画面（盤面） | shell | lib | — | — | cardsim-app, cardsim-gui-parts |
| `crates/gui-frame` | 画面（枠） | shell | lib | — | — | cardsim-app, cardsim-gui-parts |
| `crates/gui-parts` | 画面（部品） | shell | lib | — | `cards` | cardsim-app |
| `crates/gui-play` | 画面（画面） | shell | lib | — | — | cardsim-app, cardsim-gui-board, cardsim-gui-frame, cardsim-gui-parts, cardsim-gui-playback, cardsim-core(dev), cardsim-eumenides(dev), cardsim-files(dev), cardsim-kamo(dev), cardsim-record(dev), cardsim-testcards(dev) |
| `crates/gui-playback` | 画面（再生） | shell | lib | — | — | cardsim-app, cardsim-core(dev), cardsim-eumenides(dev), cardsim-testcards(dev) |
| `crates/gui-records` | 画面（画面） | shell | lib | — | — | cardsim-app, cardsim-gui-frame, cardsim-gui-parts, cardsim-eumenides(dev), cardsim-gui-play(dev), cardsim-kamo(dev), cardsim-testcards(dev) |
| `crates/kamo` | 素材 | 純粋 | lib | — | `rewrite-decks` | cardsim-core, cardsim-loadout |
| `crates/loadout` | 値 | 純粋 | lib | — | — | cardsim-core |
| `crates/locale` | 土台 | 純粋 | lib | — | — | — |
| `crates/mock-site` | 道具 | shell | lib+bin | `cardsim-mock-site` | — | cardsim-data(dev), cardsim-files(dev) |
| `crates/nerve` | 値 | 純粋 | lib | — | `lines` | cardsim-core |
| `crates/parser` | 道具 | shell | lib | — | `probe` | cardsim-cards, cardsim-core, cardsim-data, cardsim-files, cardsim-raw |
| `crates/probe` | 道具 | shell | lib | — | `belief_bench`, `belief_fingerprint`, `belief_lies`, `belief_strength`, `fusion_probe`, `fuzz`, `lethal`, `make_random_az`, `match`, `plan_count`, `prof_az`, `step_bench` | cardsim-arena, cardsim-belief, cardsim-cards, cardsim-core, cardsim-data, cardsim-deckcheck, cardsim-encode, cardsim-eumenides, cardsim-files, cardsim-kamo, cardsim-loadout, cardsim-describe(dev), cardsim-locale(dev), cardsim-record(dev), cardsim-solve(dev), cardsim-testcards(dev) |
| `crates/raw` | 組み合わせ | 純粋 | lib | — | — | cardsim-core, cardsim-data, cardsim-files(dev) |
| `crates/record` | 組み合わせ | 純粋 | lib | — | — | cardsim-core, cardsim-kamo(dev+normal), cardsim-loadout, cardsim-eumenides(dev), cardsim-testcards(dev) |
| `crates/solve` | 素材 | 純粋 | lib | — | — | cardsim-core, cardsim-cards(dev) |
| `crates/store` | サービス | shell | lib | — | — | cardsim-core, cardsim-kamo, cardsim-loadout, cardsim-record, cardsim-testcards(dev) |
| `crates/testcards` | 道具 | 純粋 | lib | — | — | cardsim-cards, cardsim-core, cardsim-data |
| `crates/vision` | 窓口 | shell | lib | — | `covers`, `eye` | cardsim-cards, cardsim-core, cardsim-cv, cardsim-data, cardsim-files, cardsim-nerve |

## 製品

```mermaid
graph TD
    subgraph entry["入口"]
        gui
        eye
    end
    subgraph interface["窓口"]
        app
        vision
    end
    subgraph service["サービス"]
        fetch
        files
        eye-port
        store
        arena
    end
    subgraph player["対局者"]
        eumenides
    end
    subgraph combination["組み合わせ"]
        deckcheck
        describe
        drift
        record
        raw
    end
    subgraph material["素材"]
        cards
        data
        kamo
        belief
        solve
        encode
    end
    subgraph value["値"]
        loadout
        nerve
    end
    subgraph foundation["土台（どこからでも読める。矢印は描かない）"]
        core
        cv
        locale
    end
    entry ~~~ interface
    interface ~~~ service
    service ~~~ player
    player ~~~ combination
    combination ~~~ material
    material ~~~ value
    value ~~~ foundation
    gui --> app
    eye --> vision
    app --> deckcheck
    app --> describe
    app --> drift
    app --> eumenides
    app --> eye-port
    app --> files
    app --> solve
    app --> store
    vision --> cards
    vision --> files
    vision --> nerve
    fetch --> raw
    files --> kamo
    files --> raw
    eye-port --> nerve
    store --> record
    arena --> eumenides
    arena --> record
    eumenides --> belief
    eumenides --> encode
    deckcheck --> cards
    describe --> data
    drift --> cards
    drift --> data
    record --> kamo
    raw --> data
    cards --> loadout
    kamo --> loadout
    app -.-> cards
    app -.-> data
    app -.-> kamo
    app -.-> loadout
    app -.-> nerve
    app -.-> record
    vision -.-> data
    fetch -.-> data
    files -.-> data
    store -.-> kamo
    store -.-> loadout
    arena -.-> loadout
    deckcheck -.-> loadout
    drift -.-> loadout
    record -.-> loadout
    linkStyle 37,38,39,40,41,42,43,44,45,46,47,48,49,50,51 stroke:#999,stroke-width:1px
    classDef shell fill:#f3e3c8,color:#000
    classDef threaded fill:#dcd3ef,color:#000
    classDef pure fill:#d6e8f5,color:#000
    class gui,eye,app,vision,fetch,files,eye-port,store shell
    class arena,eumenides threaded
    class deckcheck,describe,drift,record,raw,cards,data,kamo,belief,solve,encode,loadout,nerve,core,cv,locale pure
```

## 画面の中

```mermaid
graph TD
    subgraph entry["入口"]
        gui
    end
    subgraph screen["画面"]
        gui-play
        gui-records
    end
    subgraph frame["枠"]
        gui-frame
    end
    subgraph board["盤面"]
        gui-board
    end
    subgraph parts["部品"]
        gui-parts
    end
    subgraph playback["再生"]
        gui-playback
    end
    gui --> gui-frame
    gui --> gui-play
    gui --> gui-records
    gui-play --> gui-board
    gui-play --> gui-frame
    gui-play --> gui-parts
    gui-play --> gui-playback
    gui-records --> gui-frame
    gui-records --> gui-parts
    gui-frame --> gui-parts
    gui-board --> gui-parts
```

## 道具

```mermaid
graph TD
    subgraph tool["道具"]
        mock-site
        parser
        probe
        testcards
    end
    mock-site -.-> data
    mock-site -.-> files
    parser --> cards
    parser --> core
    parser --> data
    parser --> files
    parser --> raw
    probe --> arena
    probe --> belief
    probe --> cards
    probe --> core
    probe --> data
    probe --> deckcheck
    probe --> encode
    probe --> eumenides
    probe --> files
    probe --> kamo
    probe --> loadout
    probe -.-> describe
    probe -.-> locale
    probe -.-> record
    probe -.-> solve
    probe -.-> testcards
    testcards --> cards
    testcards --> core
    testcards --> data
```
