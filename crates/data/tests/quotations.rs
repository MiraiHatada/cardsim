//! 文面の「」で囲まれた文の取り出し。

use cardsim_data::{CardText, TextLine, TextSection};

fn text(sections: &[&[&str]]) -> CardText {
    CardText {
        sections: sections
            .iter()
            .map(|lines| TextSection {
                lines: lines
                    .iter()
                    .map(|line| TextLine {
                        text: (*line).to_string(),
                        ..TextLine::default()
                    })
                    .collect(),
            })
            .collect(),
    }
}

#[test]
fn quotations_are_the_outermost_brackets_in_order() {
    let found = text(&[&["甲に「あ」を与える。", "乙は「い「う」え」を持つ。"]]).quotations();
    assert_eq!(found, ["あ", "い「う」え"]);
}

#[test]
fn a_quotation_may_run_over_lines_but_not_over_sections() {
    let found = text(&[&["「あ", "い」"], &["「う"], &["え」"]]).quotations();
    assert_eq!(found, ["あ\nい"]);
}

#[test]
fn text_without_brackets_has_no_quotation() {
    assert!(text(&[&["甲に1ダメージ。」"]]).quotations().is_empty());
    assert!(CardText::default().quotations().is_empty());
}
