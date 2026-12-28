//! 1手の経過を、一緒に見せるものごとにまとめる。

use cardsim_app::{CardId, InstanceId, MomentEvent, MomentView, Seat, StageKind};

/// 一緒に見せる経過のまとまり。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    /// 経過の添字を発生順に並べる。最後の経過の盤面を、まとまりの後の盤面とする。
    pub members: Vec<usize>,
    /// 同時に処理する段の種類。印が無ければ `None`。
    pub stage: Option<StageKind>,
    /// `Played` と `Entered` を、手札から場への1つの動きにする。
    pub summon: bool,
}

/// 経過ごとのまとめ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// 動きが無く、前のまとまりに含めて盤面だけを進める。
    Passive,
    /// 単独で見せる。
    Alone,
    /// 続く同じ種類と一緒に見せる。個体が2度出てきたら分ける。
    Together(Option<Individual>),
}

/// 同じ対象が続くかを判定するための識別子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Individual {
    Unit(InstanceId),
    Seat(Seat),
    Crest(Seat, CardId),
}

/// 網羅の `match`。出来事の種類が増えたら、ここで決めるまで組めない。
fn role(event: &MomentEvent) -> Role {
    use Individual::{Crest, Unit};
    match *event {
        MomentEvent::TurnEnded { .. }
        | MomentEvent::FaithChanged { .. }
        | MomentEvent::PutInCemetery { .. }
        | MomentEvent::CemeteryChanged { .. }
        | MomentEvent::HandReduced { .. } => Role::Passive,
        MomentEvent::TurnStarted { .. }
        | MomentEvent::AbilityFired { .. }
        | MomentEvent::DirectAbilityStarted { .. }
        | MomentEvent::AbilityEnded { .. }
        | MomentEvent::Played { .. }
        | MomentEvent::Attacked { .. }
        | MomentEvent::LeaderLifeSet { .. }
        | MomentEvent::LeaderMarksChanged { .. }
        | MomentEvent::Entered { .. }
        | MomentEvent::Evolved { .. }
        | MomentEvent::CrestGained { .. }
        | MomentEvent::Drawn { .. }
        | MomentEvent::AddedToHand { .. }
        | MomentEvent::Burned { .. }
        | MomentEvent::DeckOut { .. } => Role::Alone,
        MomentEvent::UnitDamaged { unit, .. }
        | MomentEvent::Destroyed { unit, .. }
        | MomentEvent::Banished { unit, .. }
        | MomentEvent::ReturnedToHand { unit, .. }
        | MomentEvent::SentToCemetery { unit, .. }
        | MomentEvent::StatsChanged { unit, .. }
        | MomentEvent::TextGranted { unit, .. }
        | MomentEvent::LastWordsLost { unit }
        | MomentEvent::CountdownChanged { unit, .. }
        | MomentEvent::SigilsChanged { unit }
        | MomentEvent::Transformed { from: unit, .. } => Role::Together(Some(Unit(unit))),
        // 同じ個体のキーワードが続けて変わったときは、名前の札を重ねて見せる。
        MomentEvent::KeywordsChanged { .. } => Role::Together(None),
        MomentEvent::LeaderDamaged { seat, .. } | MomentEvent::LeaderHealed { seat, .. } => {
            Role::Together(Some(Individual::Seat(seat)))
        }
        MomentEvent::CrestLost { seat, card } => Role::Together(Some(Crest(seat, card))),
        MomentEvent::Discarded { .. } => Role::Together(None),
        MomentEvent::BanishedFromHand { seat, .. } => Role::Together(Some(Individual::Seat(seat))),
    }
}

/// `event` を `previous` と同じまとまりに入れてよい種類か。
fn same_kind(previous: &MomentEvent, event: &MomentEvent) -> bool {
    match (previous, event) {
        (
            MomentEvent::KeywordsChanged { unit: a, .. },
            MomentEvent::KeywordsChanged { unit: b, .. },
        ) => a == b,
        _ => std::mem::discriminant(previous) == std::mem::discriminant(event),
    }
}

/// 添字 `first` 以降の経過をまとめる。
pub(crate) fn assemble(moments: &[MomentView], first: usize) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut index = first;
    while index < moments.len() {
        let moment = &moments[index];
        if let Some(stage) = moment.stage {
            match groups.last_mut() {
                Some(group) if !stage.first && group.stage.is_some() => group.members.push(index),
                _ => groups.push(Group {
                    members: vec![index],
                    stage: Some(stage.kind),
                    summon: false,
                }),
            }
            index += 1;
            continue;
        }
        if role(&moment.event) == Role::Passive {
            match groups.last_mut() {
                Some(group) => group.members.push(index),
                None => groups.push(single(index)),
            }
            index += 1;
            continue;
        }
        if let Some(entered) = summon(moments, index) {
            groups.push(Group {
                members: vec![index, entered],
                stage: None,
                summon: true,
            });
            index = entered + 1;
            continue;
        }
        if !joins_previous(moments, groups.last(), index) {
            groups.push(single(index));
        } else if let Some(group) = groups.last_mut() {
            group.members.push(index);
        }
        index += 1;
    }
    groups
}

fn single(index: usize) -> Group {
    Group {
        members: vec![index],
        stage: None,
        summon: false,
    }
}

/// `Played` の次が、同じ席・同じカードの `Entered` なら、その `Entered` の添字。
fn summon(moments: &[MomentView], index: usize) -> Option<usize> {
    let MomentEvent::Played { seat, card } = moments[index].event else {
        return None;
    };
    let next = index + 1;
    matches!(
        moments.get(next).map(|moment| moment.event),
        Some(MomentEvent::Entered { seat: s, card: c, .. }) if s == seat && c == card
    )
    .then_some(next)
}

/// 印の無い経過 `index` が、直前のまとまり `group` に続けて入るか。
fn joins_previous(moments: &[MomentView], group: Option<&Group>, index: usize) -> bool {
    let Some(group) = group else {
        return false;
    };
    let event = &moments[index].event;
    let Role::Together(individual) = role(event) else {
        return false;
    };
    let shown: Vec<&MomentEvent> = group
        .members
        .iter()
        .map(|&member| &moments[member].event)
        .filter(|event| role(event) != Role::Passive)
        .collect();
    group.stage.is_none()
        && !shown.is_empty()
        && shown.iter().all(|previous| same_kind(previous, event))
        && individual.is_none_or(|individual| {
            shown
                .iter()
                .all(|previous| role(previous) != Role::Together(Some(individual)))
        })
}
