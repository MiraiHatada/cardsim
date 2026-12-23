//! キーワードの一覧 `Keywords::ALL` と、キーワードの定数との対応。

use cardsim_core::Keywords;

/// `ALL` はキーワードの定数を、1ビットずつビットの順にすべて持つ。
///
/// 定数を並べるのはこのテストの中の1か所だけ。
/// `COUNT` を上げれば長さの合わない一覧がコンパイルで落ちるが、定数を足して `COUNT` を上げ忘れ、`ALL` とこの並びにも足し忘れると通る。
/// `COUNT` が手で持つ数であるための限界。
#[test]
fn the_keyword_list_holds_every_constant_once_in_bit_order() {
    const CONSTANTS: [Keywords; Keywords::COUNT] = [
        Keywords::WARD,
        Keywords::STORM,
        Keywords::RUSH,
        Keywords::BANE,
        Keywords::DRAIN,
        Keywords::AMBUSH,
        Keywords::INTIMIDATE,
        Keywords::AURA,
        Keywords::BARRIER,
        Keywords::DOUBLE_ATTACK,
        Keywords::CANNOT_ATTACK,
        Keywords::INDESTRUCTIBLE,
        Keywords::TRIPLE_ATTACK,
        Keywords::IGNORE_WARD,
        Keywords::BANISH_ON_LEAVE,
        Keywords::DAMAGE_CAP_3,
        Keywords::CHOICE_LOCK,
        Keywords::CANNOT_ATTACK_WITHOUT_OVERFLOW,
    ];

    let mut covered = Keywords::NONE;
    for (index, keyword) in Keywords::ALL.iter().enumerate() {
        // 1ビットだけか。同じ位置の定数のビット以外を持たない。
        assert_eq!(
            keyword.without(CONSTANTS[index]),
            Keywords::NONE,
            "{keyword:?} at {index} has bits other than the constant there"
        );
        // ビットが0から隙間なく並ぶか。
        assert_eq!(
            keyword.bit_index(),
            index as u32,
            "{keyword:?} is not at bit {index}"
        );
        // 互いに違うか。
        assert!(!covered.contains(*keyword), "{keyword:?} repeats a bit");
        covered = covered.union(*keyword);
    }

    // 定数をすべて合わせた和と同じか。足した定数を一覧に足し忘れたらここで落ちる。
    let constants = CONSTANTS
        .iter()
        .fold(Keywords::NONE, |all, keyword| all.union(*keyword));
    assert_eq!(covered, constants);
}
