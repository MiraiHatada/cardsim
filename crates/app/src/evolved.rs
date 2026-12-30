//! 進化後の文面を本体の文面と比べる。

use cardsim_data::CardText;

/// 進化後の文面の1行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvolvedLine {
    pub text: String,
    /// 本体の文面にも対応する行がある。
    pub in_body: bool,
}

/// 本体と違う進化後の文面を、段ごとの行の並びで返す。
/// 進化後の文面が無いか本体と同じなら `None`。段の区切りだけの違いは無視する。
///
/// 行の最長共通部分列を求め、順序を保って1行ずつ対応付ける。
/// 行全体が一致する場合だけを対応付ける。
pub fn evolved_lines(body: &CardText, evolved: &CardText) -> Option<Vec<Vec<EvolvedLine>>> {
    fn texts(text: &CardText) -> Vec<&str> {
        text.sections
            .iter()
            .flat_map(|section| &section.lines)
            .map(|line| line.text.as_str())
            .collect()
    }
    let (body, after) = (texts(body), texts(evolved));
    if after.is_empty() || body == after {
        return None;
    }
    let mut in_body = common_lines(&body, &after).into_iter();
    let sections = evolved
        .sections
        .iter()
        .filter(|section| !section.lines.is_empty())
        .map(|section| {
            section
                .lines
                .iter()
                .map(|line| EvolvedLine {
                    text: line.text.clone(),
                    in_body: in_body.next().unwrap_or(false),
                })
                .collect()
        })
        .collect();
    Some(sections)
}

/// `after` の各行が、`body` との最長共通部分列に入るか。
/// 行が一致せず、どちらを飛ばしても最長共通部分列の長さが変わらないときは、本体の行を飛ばす。
fn common_lines(body: &[&str], after: &[&str]) -> Vec<bool> {
    // `rest[i][j]` は `body[i..]` と `after[j..]` の最長共通部分列の長さ。
    let mut rest = vec![vec![0usize; after.len() + 1]; body.len() + 1];
    for i in (0..body.len()).rev() {
        for j in (0..after.len()).rev() {
            rest[i][j] = if body[i] == after[j] {
                rest[i + 1][j + 1] + 1
            } else {
                rest[i + 1][j].max(rest[i][j + 1])
            };
        }
    }
    let mut common = vec![false; after.len()];
    let (mut i, mut j) = (0, 0);
    while i < body.len() && j < after.len() {
        if body[i] == after[j] {
            common[j] = true;
            i += 1;
            j += 1;
        } else if rest[i + 1][j] >= rest[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    common
}
