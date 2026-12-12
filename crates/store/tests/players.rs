//! プレイヤーの表：「自分」と「不明」の行と、足す・名前を変える・消す。

use std::path::{Path, PathBuf};

use cardsim_core::Seat;
use cardsim_store::{Player, PlayerId, UserStore};

/// テストのDB `user/cardsim.db`。`name` ごとに分ける。
fn temp_store(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cardsim-store-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root.join("user").join("cardsim.db")
}

/// 一時ディレクトリを片付ける。
fn clean(path: &Path) {
    let root = path
        .parent()
        .and_then(Path::parent)
        .expect("the db is under the temporary root");
    let _ = std::fs::remove_dir_all(root);
}

/// 対局の原文。先攻はロイヤル、後攻はドラゴン。
const RECORD: &str = r#"kamo 1 record full
format rotation environment:10.0
seat first player:"Alice" agent:human class:sword
seat second player:"Bob" agent:greedy class:dragon
viewpoint none
hand first:visible second:hidden

deck first source:declared
deck-name "test sword"
card 101 count:1
end-deck

deck second source:declared
deck-name "test dragon"
card 201 count:1
end-deck

opening
mulligan first return:-
mulligan second return:-

turn 1 first
play hand:1 id:101
end

result unfinished
"#;

/// プレイヤーを足してIDを返す。
fn add(store: &mut UserStore, name: &str) -> PlayerId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_player(name).expect("the player is inserted");
    write.commit().expect("the write commits");
    id
}

/// `store` のプレイヤーの並び。
fn listed(store: &UserStore) -> Vec<Player> {
    store.players().expect("the players are listed")
}

/// 新しいDBは「不明」と「自分」の2行を持ち、足したプレイヤーはIDの昇順に並ぶ。
#[test]
fn players_start_with_the_user_and_are_listed_by_id() {
    let path = temp_store("players-new");
    let mut store = UserStore::open(&path).expect("the store opens");
    assert_eq!(
        listed(&store),
        [
            Player {
                id: PlayerId::UNKNOWN,
                name: None
            },
            Player {
                id: PlayerId::SELF,
                name: None
            }
        ],
        "the unnamed player's row and the user's row are the only ones"
    );

    let alice = add(&mut store, " Alice ");
    let bob = add(&mut store, "Bob");
    assert_eq!(alice, PlayerId::new(2));
    assert_eq!(bob, PlayerId::new(3));
    assert_eq!(
        listed(&store),
        [
            Player {
                id: PlayerId::UNKNOWN,
                name: None
            },
            Player {
                id: PlayerId::SELF,
                name: None
            },
            Player {
                id: alice,
                name: Some("Alice".to_string())
            },
            Player {
                id: bob,
                name: Some("Bob".to_string())
            }
        ],
        "a name is trimmed and ids are ascending"
    );

    // 重なる名前は断り、何も足さない。
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .insert_player(" Alice")
            .expect_err("the name is taken");
        assert!(error.contains("already exists"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    assert_eq!(listed(&store).len(), 4);
    clean(&path);
}

/// 空・空白だけ・制御文字を含む名前は断る。
#[test]
fn an_empty_whitespace_or_control_name_is_refused() {
    let path = temp_store("players-names");
    let mut store = UserStore::open(&path).expect("the store opens");
    for name in ["", " \t ", "改行\nあり"] {
        let mut write = store.write().expect("the write starts");
        let error = write.insert_player(name).expect_err("the name is refused");
        assert!(error.contains("player name"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    assert_eq!(listed(&store).len(), 2);
    clean(&path);
}

/// 「自分」の名前も変えられる。同じ名前は成功にし、ほかのプレイヤーの名前なら断る。
#[test]
fn the_user_can_be_renamed() {
    let path = temp_store("players-rename");
    let mut store = UserStore::open(&path).expect("the store opens");
    let alice = add(&mut store, "Alice");
    {
        let mut write = store.write().expect("the write starts");
        write
            .rename_player(PlayerId::SELF, " Me ")
            .expect("the user takes a name");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        listed(&store)[1].name.as_deref(),
        Some("Me"),
        "the user's name is written"
    );

    // 同じ名前を書き直しても成功し、何も変えない。
    {
        let mut write = store.write().expect("the write starts");
        write
            .rename_player(PlayerId::SELF, "Me")
            .expect("the same name is accepted");
        write.commit().expect("the write commits");
    }
    assert_eq!(listed(&store)[1].name.as_deref(), Some("Me"));

    // ほかのプレイヤーの名前は重ねられない。
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .rename_player(PlayerId::SELF, "Alice")
            .expect_err("the name is taken");
        assert!(error.contains("already exists"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    assert_eq!(
        listed(&store)[1].name.as_deref(),
        Some("Me"),
        "the name stays"
    );
    assert_eq!(listed(&store)[2].id, alice);

    // 「不明」の行は名前を変えられない。
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .rename_player(PlayerId::UNKNOWN, "Someone")
            .expect_err("the unnamed player cannot be renamed");
        assert!(error.contains("unnamed"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }

    // 無いプレイヤーの名前は変えられない。
    {
        let mut write = store.write().expect("the write starts");
        assert!(write.rename_player(PlayerId::new(999), "Nobody").is_err());
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    clean(&path);
}

/// プレイヤーは、どの記録の席にも当たっていなければ消せる。
/// 「自分」と、ごみ箱の記録だけに当たっているプレイヤーも消せない。
#[test]
fn a_player_can_be_deleted_only_when_no_record_names_it() {
    let path = temp_store("players-delete");
    let mut store = UserStore::open(&path).expect("the store opens");
    let alice = add(&mut store, "Alice");
    let bob = add(&mut store, "Bob");
    {
        let mut write = store.write().expect("the write starts");
        write.delete_player(alice).expect("Alice is unused");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        listed(&store)
            .iter()
            .map(|player| player.id)
            .collect::<Vec<_>>(),
        [PlayerId::UNKNOWN, PlayerId::SELF, bob]
    );

    // 記録の席に当てたプレイヤーは消せない。
    let record = {
        let mut write = store.write().expect("the write starts");
        let record = write.insert_record(RECORD).expect("the record is inserted");
        write
            .set_record_player(record, Seat::First, Some(bob))
            .expect("Bob is bound to the first seat");
        write.commit().expect("the write commits");
        record
    };
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .delete_player(bob)
            .expect_err("Bob is bound to a record");
        assert!(error.contains("bound"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }

    // ごみ箱の記録も数える。
    store.trash_record(record).expect("the record is trashed");
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .delete_player(bob)
            .expect_err("the trashed record still names Bob");
        assert!(error.contains("bound"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }

    // 結びを外せば消せる。
    store
        .restore_record(record)
        .expect("the record is restored");
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_player(record, Seat::First, None)
            .expect("Bob is unbound");
        write.commit().expect("the write commits");
    }
    {
        let mut write = store.write().expect("the write starts");
        write.delete_player(bob).expect("Bob is unused again");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        listed(&store)
            .iter()
            .map(|player| player.id)
            .collect::<Vec<_>>(),
        [PlayerId::UNKNOWN, PlayerId::SELF]
    );

    // 「自分」と「不明」と無いプレイヤーは消せない。
    let mut write = store.write().expect("the write starts");
    let error = write
        .delete_player(PlayerId::SELF)
        .expect_err("the user cannot be deleted");
    assert!(error.contains("user"), "{error}");
    let error = write
        .delete_player(PlayerId::UNKNOWN)
        .expect_err("the unnamed player cannot be deleted");
    assert!(error.contains("unnamed"), "{error}");
    assert!(write.delete_player(PlayerId::new(999)).is_err());
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}
