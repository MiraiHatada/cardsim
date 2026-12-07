//! テストが共有する、文書の例。

#![allow(
    dead_code,
    reason = "the test binaries use different parts of the shared examples"
)]

/// 例の1行を差し替え、差し替えた行の番号を返す。
pub(crate) fn replace(text: &str, old: &str, new: &str) -> (String, u32) {
    let mut lines: Vec<String> = text.lines().map(std::string::ToString::to_string).collect();
    let index = lines
        .iter()
        .position(|line| line.contains(old))
        .unwrap_or_else(|| panic!("{old} is not in the example"));
    lines[index] = lines[index].replace(old, new);
    (lines.join("\n") + "\n", index as u32 + 1)
}

/// 例の行の前に1行を足し、足した行の番号を返す。
pub(crate) fn insert_before(text: &str, anchor: &str, new: &str) -> (String, u32) {
    let mut lines: Vec<String> = text.lines().map(std::string::ToString::to_string).collect();
    let index = lines
        .iter()
        .position(|line| line.contains(anchor))
        .unwrap_or_else(|| panic!("{anchor} is not in the example"));
    lines.insert(index, new.to_string());
    (lines.join("\n") + "\n", index as u32 + 1)
}

/// 例の中で行全体が一致する最初の行を差し替え、その行の番号を返す。
pub(crate) fn replace_exact(text: &str, old: &str, new: &str) -> (String, u32) {
    let mut lines: Vec<String> = text.lines().map(std::string::ToString::to_string).collect();
    let index = lines
        .iter()
        .position(|line| line == old)
        .unwrap_or_else(|| panic!("{old} is not a line of the example"));
    lines[index] = new.to_string();
    (lines.join("\n") + "\n", index as u32 + 1)
}

/// `needle` を含む最初の行の番号。
pub(crate) fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("{needle} is not in the example")) as u32
        + 1
}

pub(crate) const REPRODUCIBLE: &str = r#"kamo 1 record full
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
"#;

pub(crate) const REPLAY_ONLY: &str = r#"kamo 1 record observed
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
"#;

pub(crate) const DECK: &str = r#"damo 1
format rotation environment:10.3
deck-name "星を数える軸"
class sword
card 11111110 [星読みの見習い] count:3
card 11112110 [月影の番人] count:2
"#;

pub(crate) const GUESS: &str = r"kamo 1 guess
format rotation environment:10.3
record 0123456789abcdef

deck second source:assumed
card 11112110 [月影の番人] count:3
end-deck
";
