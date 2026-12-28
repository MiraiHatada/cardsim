//! 文面の区切りの中の能力を読む。

use super::body::{Body, LastRef, parse_body};
use super::printed::remove_special_lines;
use super::{
    Ability, AbilityHome, Applied, CardKind, ChoiceFilter, ChoiceSpec, Cond, Ctx, Cur, Effect,
    FusionFilter, IN_HAND, MAX_FUSION_MATERIALS, ONCE_PER_TURN, Segment, SegmentParse, Target,
    TokenTrigger, Trigger, Unread, Value, Vars, is_replacement_only, keyword_of, take_cond_header,
    take_cond_prefix, take_fusion_material, take_trigger_sentence, trigger_of_token, try_instead,
};
use cardsim_core::effect::Event;
use cardsim_core::{Actor, AtTrigger, EvolutionKind, EvolutionMethod, TurnSide, Watch, Zone};

pub(super) fn parse_segment(
    segment: &Segment,
    ctx: &Ctx,
    vars: Vars,
) -> Result<SegmentParse, Unread> {
    let text = remove_special_lines(&segment.text());
    let mut cur = Cur::new(&text);
    cur.skip_ws();
    // 静的な接頭辞はすでに集めた。ここでは飛ばすだけ。
    loop {
        let mut probe = cur;
        match probe.take_tag() {
            Some(token) if keyword_of(token).is_some() || token.starts_with("カウントダウン") =>
            {
                cur = probe;
                cur.skip_ws();
            }
            _ => break,
        }
    }
    if cur.done() {
        return Ok(SegmentParse::None);
    }

    let mut trigger: Option<Trigger> = None;
    let mut in_hand = false;
    let mut in_deck = false;
    let mut enhance: Option<u8> = None;
    let mut conds: Vec<Cond> = Vec::new();
    let mut once_per_turn = false;
    let mut sigil_cost: Option<u8> = None;
    let mut necromancy: Option<u8> = None;
    let mut mode_block: Option<ModeBlock> = None;
    // 「【融合】アーティファクト・アミュレット」：印刷された素材のフィルター。
    let mut fusion_material: Option<FusionFilter> = None;

    loop {
        cur.skip_ws();
        // 「【覚醒】なら、…」：条件のヘッダーの後に なら、 が続くことがある。
        if cur.eat("なら、") {
            continue;
        }
        // 「コスト1【アクト】」
        let mut probe = cur;
        if probe.eat("コスト")
            && let Some(n) = probe.take_u8()
            && probe.eat("【アクト】")
        {
            trigger = Some(Trigger::Engage(n));
            cur = probe;
            continue;
        }
        // 「【…】」 の見出し。
        let mut probe = cur;
        if let Some(token) = probe.take_tag() {
            // 「【ファンファーレ】と同じ能力が働く。」：参照で、ヘッダーではない。
            if probe.eat("と同じ能力が働く") && (probe.eat("。") || probe.rest().trim().is_empty())
            {
                return Ok(SegmentParse::SameAbility {
                    source: trigger_of_token(token),
                    own: trigger,
                    prefix: Vec::new(),
                    prefix_choices: Vec::new(),
                });
            }
            let simple = match token {
                "ファンファーレ" => Some(Trigger::Fanfare),
                "ラストワード" => Some(Trigger::last_words()),
                "進化時" => Some(Trigger::Evolve),
                "超進化時" => Some(Trigger::SuperEvolve),
                "攻撃時" => Some(Trigger::strike()),
                "交戦時" => Some(Trigger::clash()),
                "スペルブースト時" => Some(Trigger::spellboosted()),
                "アクト" => Some(Trigger::Engage(0)),
                "融合" => Some(Trigger::Fused),
                _ => None,
            };
            if let Some(t) = simple {
                trigger = Some(t);
                cur = probe;
                // 「【融合】アーティファクト・アミュレット」：ヘッダーの直後の素材の宣言はカードの印刷された融合のフィルター。
                if t == Trigger::Fused
                    && let Some(filter) = take_fusion_material(&mut cur, ctx)
                {
                    fusion_material = Some(filter);
                }
                continue;
            }
            // 「【土の印】」「【証拠】」：アミュレットのタイプの見出し。印刷された性質で、能力ではない。
            // データのタイプ8・21が同じことを言う [rule:evidence.type]。
            if token == "土の印" || token == "証拠" {
                cur = probe;
                continue;
            }
            if let Some(rest) = token.strip_prefix("エンハンス_")
                && let Ok(n) = rest.parse::<u8>()
            {
                enhance = Some(n);
                conds.push(Cond::Enhanced(n));
                cur = probe;
                continue;
            }
            if let Some(rest) = token.strip_prefix("コンボ_")
                && let Ok(n) = rest.parse::<u8>()
            {
                conds.push(Cond::ComboAtLeast(n));
                cur = probe;
                continue;
            }
            if let Some(rest) = token.strip_prefix("連携_")
                && let Ok(n) = rest.parse::<u8>()
            {
                conds.push(Cond::RallyAtLeast(n));
                cur = probe;
                continue;
            }
            if token == "覚醒" {
                conds.push(Cond::Overflow);
                cur = probe;
                continue;
            }
            if token == "奥義" {
                conds.push(Cond::GaugeAtLeast(10));
                cur = probe;
                continue;
            }
            if token == "解放奥義" {
                conds.push(Cond::GaugeAtLeast(15));
                cur = probe;
                continue;
            }
            if let Some(rest) = token.strip_prefix("土の秘術_")
                && let Ok(n) = rest.parse::<u8>()
            {
                sigil_cost = Some(n);
                cur = probe;
                continue;
            }
            if let Some(rest) = token.strip_prefix("ネクロマンス_")
                && let Ok(n) = rest.parse::<u8>()
            {
                necromancy = Some(n);
                cur = probe;
                continue;
            }
            if token == "モード" {
                // 能力の先頭の【モード】のヘッダー（本体の途中は `parse_body` が読む）。
                let Some(block) = take_mode_block(
                    &mut cur,
                    ctx,
                    vars.clone(),
                    LastRef::None,
                    trigger,
                    settles_trigger(trigger),
                    plays_the_card(trigger, ctx, enhance),
                )?
                else {
                    break;
                };
                mode_block = Some(block);
                cur.consume_all();
                break;
            }
        }
        if cur.eat(IN_HAND) {
            in_hand = true;
            continue;
        }
        if cur.eat("デッキで働く。") {
            in_deck = true;
            continue;
        }
        if cur.eat(ONCE_PER_TURN) {
            once_per_turn = true;
            continue;
        }
        break;
    }

    // 「【ファンファーレ】と同じ能力が働く。」：前の能力をコピーする。
    // すでに段のある能力を終えることもあるので、その前の文は普通に読み、参照をその後に足す。
    let reference = split_same_ability(cur.rest()).map(|(prefix, source)| {
        cur = Cur::new(prefix);
        source
    });

    // 文として書かれたトリガー（「自分のターン終了時、…」）。
    if trigger.is_none()
        && let Some(t) = take_trigger_sentence(&mut cur, in_hand, ctx)
    {
        trigger = Some(t);
    }
    // 「デッキで働く。」：デッキにある間のターンの区切りのトリガーだけがある。
    if in_deck {
        trigger = Some(match trigger {
            Some(t)
                if t == Trigger::On(
                    Watch::on(Event::TurnStart(TurnSide::Own))
                        .by(Actor::Nobody)
                        .at(Zone::FIELD),
                ) =>
            {
                Trigger::On(
                    Watch::on(Event::TurnStart(TurnSide::Own))
                        .by(Actor::Nobody)
                        .at(Zone::DECK),
                )
            }
            Some(t)
                if t == Trigger::On(
                    Watch::on(Event::TurnEnd(TurnSide::Own))
                        .by(Actor::Nobody)
                        .at(Zone::FIELD),
                ) =>
            {
                Trigger::On(
                    Watch::on(Event::TurnEnd(TurnSide::Own))
                        .by(Actor::Nobody)
                        .at(Zone::DECK),
                )
            }
            _ => return Err("an ability in the deck without a turn trigger".into()),
        });
    }
    // 「これに【融合】したとき、…」は同じ行の【融合】のヘッダーの繰り返し（「【融合】アーティファクト・アミュレット\nこれに【融合】したとき、…」）。
    if trigger == Some(Trigger::Fused) {
        cur.eat("これに【融合】したとき、");
        cur.skip_ws();
    }

    let mut body = Body::new(vars);
    body.trigger = trigger;
    body.settles = settles_trigger(trigger);
    body.set_last(trigger.map(trigger_subject).unwrap_or_default());
    body.at_play = plays_the_card(trigger, ctx, enhance);
    if trigger
        == Some(Trigger::On(
            Watch::on(Event::Played)
                .by(Actor::Ally)
                .at(Zone::FIELD)
                .at_trigger(AtTrigger::AllyCardPlayedSameCostOnBoard),
        ))
    {
        body.played_cost = Some(false);
    }
    parse_body(&mut cur, ctx, &mut body)?;
    if body.played_cost == Some(false) {
        return Err("the X of the played card has no definition".into());
    }

    let mut choices = std::mem::take(&mut body.choices);
    // 「【融合】」は能力の1つの選択の枠で素材を選ぶ。
    // スクリプトは手札全体を上限として書く（`MAX_FUSION_MATERIALS` = 8。枚数の指定が無ければ一度に何枚でも融合できる）。
    if let Some(filter) = fusion_material {
        choices.push(ChoiceSpec {
            filter: ChoiceFilter::FusionMaterial(filter),
            count: Value::Const(MAX_FUSION_MATERIALS),
        });
    }
    let last = body.last;
    if let Some(source) = reference {
        // 参照の前の文は能力自身の段。参照は前の能力の効果（と選択）を足す。
        return Ok(SegmentParse::SameAbility {
            source,
            own: trigger,
            prefix: body.steps,
            prefix_choices: choices,
        });
    }
    // Xの定義だけの区切り（「Xは2から始まる。」）は能力ではない。
    if trigger.is_none() && choices.is_empty() && body.steps.is_empty() && mode_block.is_none() {
        return Ok(SegmentParse::None);
    }
    if trigger.is_none() && enhance.is_some() {
        // 【エンハンス_n】だけなら、エンハンスのときだけ働くファンファーレ。
        trigger = Some(Trigger::Fanfare);
    }
    let mut effect = body.assemble();
    if let Some(block) = mode_block {
        let ModeBlock {
            count,
            all_cond,
            effects: modes,
            extra,
        } = block;
        let options = modes.len() as u8;
        // 【モード】の選択肢は「その能力が働く」の文の位置で働き、ヘッダーと選択肢の間の文はその後に続く（スクリプトはモードを先に置く）。
        let mut steps = Vec::new();
        steps.push(Effect::Modes(modes));
        let extra_effect = extra.assemble();
        if !matches!(extra_effect, Effect::Seq(ref v) if v.is_empty()) {
            steps.push(extra_effect);
        }
        effect = if steps.len() == 1 {
            steps.pop().expect("one")
        } else {
            Effect::Seq(steps)
        };
        choices = vec![ChoiceSpec {
            filter: ChoiceFilter::Mode(options),
            count: mode_choice_count(all_cond, count, options),
        }];
    }
    if once_per_turn {
        effect = Effect::OncePerTurn(Box::new(effect));
    }
    if let Some(cost) = sigil_cost {
        effect = Effect::EarthRite {
            cost,
            then: Box::new(effect),
        };
    }
    if let Some(cost) = necromancy {
        effect = Effect::Necromancy {
            cost,
            then: Box::new(effect),
        };
    }
    effect = wrap_conditions(conds, effect, &mut choices);
    // 手札にある間に働く能力（【スペルブースト時】・【融合】したとき・「手札で働く。」）を持つカードの「これは『…』に変身する」：カード自身が手札で新しいカードになる（`Effect::TransformThis`）。
    // 場のユニットではない。
    if in_hand || matches!(trigger, Some(t) if t == Trigger::spellboosted() || t == Trigger::Fused)
    {
        effect = transform_this(effect);
    }
    let Some(trigger) = trigger
        .or_else(|| (ctx.kind == CardKind::Spell && enhance.is_none()).then_some(Trigger::Spell))
    else {
        return Err("no trigger and not a spell".into());
    };
    let ability = Ability {
        trigger,
        choices,
        effect,
        home: AbilityHome::Card,
    };
    Ok(SegmentParse::Ability { ability, last })
}

/// 「これは『…』に変身する」 → `TransformThis`（手札にある間のカード自身）。
/// 手札で働く能力に使う。場では同じ文が `Effect::Transform(This, …)`。
fn transform_this(effect: Effect) -> Effect {
    let effect = crate::morph::map_children(effect, &mut transform_this);
    match effect {
        Effect::Transform(Target::This, id) => Effect::TransformThis(id),
        other => other,
    }
}

/// 行の頭の【超進化時】・【エンハンス_n】の見出し。
#[derive(Clone, Copy, Debug)]
pub(super) enum PlayModeHeading {
    SuperEvolve,
    Enhance(u8),
}

impl PlayModeHeading {
    /// 行の頭の見出し（無ければ `None`）。
    fn of(text: &str) -> Option<Self> {
        if text.starts_with("【超進化時】") || text.starts_with(SUPER_EVOLVED_TRIGGER) {
            return Some(PlayModeHeading::SuperEvolve);
        }
        let rest = text.strip_prefix("【エンハンス_")?;
        let (digits, _) = rest.split_once('】')?;
        Some(PlayModeHeading::Enhance(digits.parse().ok()?))
    }

    /// 見出しが表す条件。どちらもプレイした時点で決まる。
    fn cond(self) -> Cond {
        match self {
            PlayModeHeading::SuperEvolve => Cond::SuperEvolving,
            PlayModeHeading::Enhance(n) => Cond::Enhanced(n),
        }
    }

    /// 置き換えが作った新しい効果の能力。【超進化時】はトリガーが条件を表す。【エンハンス_n】は能力のトリガーが同じままで、条件がプレイの条件。
    pub(super) fn ability(self, effect: Effect, previous: Trigger) -> Ability {
        match self {
            PlayModeHeading::SuperEvolve => Ability::new(Trigger::SuperEvolve, effect),
            PlayModeHeading::Enhance(n) => {
                Ability::new(previous, Effect::If(Cond::Enhanced(n), Box::new(effect)))
            }
        }
    }
}

/// かたまりの最初の行が【超進化時】・【エンハンス_n】の見出しで始まるとき、その見出し。
pub(super) fn play_mode_heading(chunk: &Segment) -> Option<PlayModeHeading> {
    let line = chunk
        .lines
        .iter()
        .find(|line| !line.text.trim().is_empty())?;
    PlayModeHeading::of(line.text.trim_start())
}

/// 「これが超進化したとき、」：`<sev>` の行のトリガーの文で、【超進化時】と同じ時点（`Cond::SuperEvolving`）。
const SUPER_EVOLVED_TRIGGER: &str = "これが超進化したとき、";

/// 見出しの行が、前の能力を変えるか、新しい能力になるか。
pub(super) enum Modification {
    /// 見出しの行は前の能力を変えない（独自の能力として読む）。
    NotApplicable,
    /// 見出しの行は前の能力の値・枚数・回数・選択を変えた（能力は増えない）。
    Folded,
    /// 見出しの行の置き換えが新しい効果を作った（能力が1つ増える）。
    Split(Effect),
    /// 見出しの行は前の能力に畳み込まず、超進化だけの能力になる（能力が1つ増える）。
    /// 前の【進化時】が加えたカードを指す「それ」を、同じ能力の中の `Added` でなく、能力をまたぐ `AddedThisActivation` として読む [rule:referent.evolve-and-super]。
    Separate { effect: Effect, last: LastRef },
}

/// 【超進化時】・【エンハンス_n】の見出しの行を、前の能力に当てる。
/// 置き換え（「NではなくM」）だけの行は、前の文の値・枚数・回数を変えるか、選択の「すべて」への置き換えとして新しい効果を作る。
pub(super) fn apply_play_mode_modification(
    chunk: &Segment,
    heading: PlayModeHeading,
    previous: &mut Ability,
    last: LastRef,
    ctx: &Ctx,
    vars: Vars,
) -> Result<Modification, Unread> {
    let text = remove_special_lines(&chunk.text());
    let mut cur = Cur::new(&text);
    cur.skip_ws();
    let mut trigger_sentence = false;
    match heading {
        // 【超進化時】のヘッダーは変更の条件で、トリガーではない。超進化は【進化時】も誘発するので、変更は前の能力に畳み込む。
        // 前の【進化時】が加えたカードを指す「それ」の行だけは、`from_the_evolve` で別の能力にする。
        PlayModeHeading::SuperEvolve => {
            let mut probe = cur;
            if probe.take_tag() == Some("超進化時") {
                cur = probe;
                cur.skip_ws();
            } else if probe.eat(SUPER_EVOLVED_TRIGGER) {
                cur = probe;
                cur.skip_ws();
                trigger_sentence = true;
            }
        }
        PlayModeHeading::Enhance(_) => {
            let mut probe = cur;
            if probe.take_tag().is_some() {
                cur = probe;
                cur.skip_ws();
            }
        }
    }
    let cond = heading.cond();
    let mut body = Body::new(vars);
    body.steps.push(previous.effect.clone());
    body.choices = previous.choices.clone();
    body.set_last(last);
    let applied = try_instead(&mut cur, &mut body, &cond);
    // 【超進化時】の本文が「それ」で始まり、前の【進化時】の終わりで「それ」の指す先が手札に加えたカードのとき、その「それ」は【進化時】が加えたカードを指す[rule:referent.evolve-and-super]。
    // 「これが超進化したとき、…」の行はスクリプトでは前の能力に `If(SuperEvolving, …)` と書くので、この読みは掛けない。
    let refers_to_the_evolve = applied.is_none()
        && previous.trigger == Trigger::Evolve
        && matches!(heading, PlayModeHeading::SuperEvolve)
        && !trigger_sentence
        && matches!(last, LastRef::Added)
        && cur.peek("それ");
    // 前の【進化時】の効果が「手札に加える段を最後に1つだけ持ち、それより前の段は手札に触れない」と決まるときだけ読む。
    // 決められない形は、前の能力に畳み込まず未読で残す。
    // `AddedThisActivation` は前の能力が加えた・引いたカードすべてなので、文面の「それ」より広くなる形を読んではいけない。
    let from_the_evolve = refers_to_the_evolve && added_cards_are_the_last_step(&previous.effect);
    if refers_to_the_evolve && !from_the_evolve {
        return Err(
            "a super-evolve reference to the evolve's added cards in an undetermined shape".into(),
        );
    }
    match applied {
        None => {
            // 前の能力に畳み込むのは、前の能力が【進化時】か「これが進化したとき」で、見出しが【超進化時】で、本文が「これが超進化したとき、…」（`trigger_sentence`）か「それ」で始まる行だけ。
            // それ以外の文は独自の【超進化時】の能力として読む。
            // 前の【進化時】が加えたカードを指す「それ」は、この分岐の前に `from_the_evolve` で扱いを決めている。
            let folds = previous.trigger == Trigger::Evolve
                || previous.trigger
                    == Trigger::On(
                        Watch::on(Event::Evolved {
                            kind: EvolutionKind::Either,
                            method: EvolutionMethod::Either,
                        })
                        .by(Actor::This)
                        .at(Zone::FIELD),
                    );
            if !(matches!(heading, PlayModeHeading::SuperEvolve)
                && folds
                && (trigger_sentence || cur.peek("それ")))
            {
                return Ok(Modification::NotApplicable);
            }
        }
        Some(_) if cur.done() => {
            // 置き換えだけの行：能力を増やすかどうかは置き換えの形で決まる。
            // 「すべて」への置き換えは、選択を空にする条件を前の能力に残し、置き換えた効果を新しい能力にする。
            let mut split = None;
            if applied == Some(Applied::AddsStep)
                && let Some(Effect::If(_, branch)) = body.steps.pop()
            {
                split = Some(*branch);
            }
            previous.choices = std::mem::take(&mut body.choices);
            previous.effect = body.assemble();
            return Ok(match split {
                Some(effect) => Modification::Split(effect),
                None => Modification::Folded,
            });
        }
        Some(_) => {}
    }
    let mut added = body.child();
    added.set_last(if from_the_evolve {
        LastRef::AddedThisActivation
    } else {
        last
    });
    parse_body(&mut cur, ctx, &mut added)?;
    if !added.choices.is_empty() {
        return Err("a choice in a super-evolve-only change".into());
    }
    let last_after = added.last;
    let effect = added.assemble();
    if from_the_evolve {
        if matches!(effect, Effect::Seq(ref steps) if steps.is_empty()) {
            return Err("a super-evolve line that refers to the evolve has no effect".into());
        }
        return Ok(Modification::Separate {
            effect,
            last: last_after,
        });
    }
    let mut changed = applied == Some(Applied::InPlace);
    if !matches!(effect, Effect::Seq(ref steps) if steps.is_empty()) {
        body.steps.push(Effect::If(cond, Box::new(effect)));
        changed = true;
    }
    if !changed {
        return Ok(Modification::NotApplicable);
    }
    previous.choices = std::mem::take(&mut body.choices);
    previous.effect = body.assemble();
    Ok(Modification::Folded)
}

/// 効果が、手札に加える段を最後に1つだけ持ち、それより前の段が手札に触れないと分かるとき真。
/// この形なら、能力の終わりの「それ」が指すカードと、その能力が加えたカードすべて（`AddedThisActivation`）が一致する [rule:referent.evolve-and-super]。
/// 加える段が無い・最後でない・手札に触れるか分からない段がほかにあるときは決められない。
fn added_cards_are_the_last_step(effect: &Effect) -> bool {
    match effect {
        Effect::Seq(steps) => {
            let Some((last, earlier)) = steps.split_last() else {
                return false;
            };
            adds_cards_to_hand(last) && earlier.iter().all(does_not_touch_hand)
        }
        // 段が1つだけなら、それが最後の段。
        last => adds_cards_to_hand(last),
    }
}

/// 手札に加える段のうち、「それ」の指す先を `Added` にする段。
/// 増やすときは、その段が `Added` を書き込むことを確かめる。
fn adds_cards_to_hand(effect: &Effect) -> bool {
    // 相手のデッキのランダムなカードのコピーを手札に加える（`rule_copy_enemy_deck`）。
    matches!(effect, Effect::CopyEnemyDeck(_))
}

/// 手札に加えない・引かないと型から言える段。増やすときは、その理由を1行書く。
fn does_not_touch_hand(effect: &Effect) -> bool {
    // 手札を捨てるだけで、加えない・引かない。
    matches!(effect, Effect::DiscardHand)
}

/// 区切りを能力ごとの1かたまりに分ける：トリガーのヘッダーで始まる行は新しい能力を始める（進化だけの行と超進化だけの行が同じ区切りを共有することがある）。
/// トリガーの文で始まる行（「自分のターン開始時、…」）も同じ。
/// 1つの `<hr>` の区切りが2つの能力を持つことがある（「…。自分のリーダーが回復したとき、…。」）。
pub(super) fn ability_chunks(segment: &Segment, ctx: &Ctx) -> Vec<Segment> {
    const TRIGGER_TAGS: [&str; 9] = [
        "【ファンファーレ】",
        "【ラストワード】",
        "【進化時】",
        "【超進化時】",
        "【攻撃時】",
        "【交戦時】",
        "【スペルブースト時】",
        "【アクト】",
        "【融合】",
    ];
    let mut chunks: Vec<Segment> = Vec::new();
    let mut current = Segment::default();
    for line in &segment.lines {
        let text = line.text.trim_start();
        let starts_trigger = TRIGGER_TAGS.iter().any(|tag| text.starts_with(tag))
            || starts_trigger_sentence(text, ctx);
        // 【エンハンス_n】の見出しが行の頭にあり、その行が置き換えだけのときは、行の頭で能力を分ける（前の文に当てるか新しい能力にするかは `apply_play_mode_modification` が決める）。
        let starts_play_mode = starts_with_enhance_replacement(text);
        if (starts_trigger || starts_play_mode) && !current.lines.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        current.lines.push(line.clone());
    }
    if !current.lines.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// 行の頭の【エンハンス_n】の見出しの後ろが置き換え（「…ではなく…」）だけでできているとき真。その行は効果を持たないので、前の文に当てる。
fn starts_with_enhance_replacement(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("【エンハンス_") else {
        return false;
    };
    let Some((digits, after)) = rest.split_once('】') else {
        return false;
    };
    digits.parse::<u8>().is_ok() && is_replacement_only(after)
}

/// トリガーの文で始まる行は、同じ `<hr>` の区切りの新しい能力を始める。
/// 「これが超進化したとき、」も含む：その行は前の能力を変える（`apply_play_mode_modification`）ので、独自のかたまりが要る。
fn starts_trigger_sentence(text: &str, ctx: &Ctx) -> bool {
    if text.starts_with(SUPER_EVOLVED_TRIGGER) {
        return true;
    }
    // トリガーの文はどれもこのどれかで始まる。ほとんどの行はそうではなく、下の確認はタイプ名をたどる。
    if !text.starts_with(['自', '相', 'こ', '『']) {
        return false;
    }
    let mut cur = Cur::new(text);
    take_trigger_sentence(&mut cur, false, ctx).is_some()
}

/// 契機の時点で条件が決まる誘発能力か [rule:resolve.condition-at-event]。
/// `Body::assemble` は誘発能力とプレイ時の能力で「その後、」に続く条件を `Effect::Afterwards` で包む [rule:resolve.afterwards]。
fn settles_trigger(trigger: Option<Trigger>) -> bool {
    trigger.and_then(Trigger::watch).is_some()
}

/// カードをプレイしたときに働く能力か（【ファンファーレ】とスペル）。トリガーの無い能力は、スペルか【エンハンス】の【ファンファーレ】。
fn plays_the_card(trigger: Option<Trigger>, ctx: &Ctx, enhance: Option<u8>) -> bool {
    match trigger {
        Some(t) => t == Trigger::Fanfare,
        None => ctx.kind == CardKind::Spell || enhance.is_some(),
    }
}

/// 他のユニットで誘発するトリガーの「それ」：出た・攻撃したユニット。
pub(super) fn trigger_subject(trigger: Trigger) -> LastRef {
    let Some(watch) = trigger.watch() else {
        return LastRef::None;
    };
    if watch.zone != Zone::FIELD {
        return LastRef::None;
    }
    match (watch.event, watch.actor) {
        (Event::Entered, Actor::Ally | Actor::OtherAlly | Actor::Enemy)
        | (Event::Played, Actor::OtherAlly)
        | (Event::Attacked { .. }, Actor::Ally | Actor::Enemy)
        | (Event::Evolved { .. }, Actor::Ally | Actor::OtherAlly)
        | (Event::Drawn, Actor::Ally) => LastRef::Entering,
        _ => LastRef::None,
    }
}

/// 【モード】の「…なら、1つを選ぶのではなくすべて。」：条件と、その文を除いたテキスト。選択肢の前に置くことも後ろに置くこともある。
fn take_mode_all(text: &str) -> (Option<Cond>, String) {
    let mut kept: Vec<&str> = Vec::new();
    let mut all = None;
    for line in text.lines() {
        if all.is_none() {
            let mut cur = Cur::new(line);
            cur.skip_ws();
            let mut probe = cur;
            let cond = take_cond_prefix(&mut probe, None).or_else(|| take_cond_header(&mut probe));
            let phrase =
                probe.eat("1つを選ぶのではなくすべて") || probe.eat("1枚を選ぶのではなくすべて");
            let _ = probe.eat("。");
            if let Some(cond) = cond
                && phrase
                && probe.rest().trim().is_empty()
            {
                all = Some(cond);
                continue;
            }
        }
        kept.push(line);
    }
    (all, kept.join("\n"))
}

/// 【モード】の文の後のテキストを（選択肢より前の本体、「（1）…」のかたまり）に分ける。
/// モードのヘッダーの後に効果を足すカード（「【奥義】これは進化する。」）もある。
fn split_option_block(text: &str) -> Result<(&str, &str), Unread> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let is_option = trimmed.strip_prefix('（').is_some_and(|l| {
            l.find('）').is_some_and(|end| {
                !l[..end].is_empty() && l[..end].chars().all(|c| c.is_ascii_digit())
            })
        });
        if is_option {
            return Ok((&text[..offset], &text[offset..]));
        }
        offset += line.len();
    }
    Err("no options after the 【モード】 header".into())
}

/// 【モード】のかたまり：ヘッダーの後の文、「1つを選ぶのではなくすべて」の条件（条件で選択肢を選ぶことがある）、ヘッダーと選択肢の間の文、選択肢自身。
pub(super) struct ModeBlock {
    pub(super) count: u8,
    pub(super) all_cond: Option<Cond>,
    pub(super) effects: Vec<Effect>,
    /// 【モード】のヘッダーと選択肢の間の文。選んだ選択肢の後に働く。
    pub(super) extra: Body,
}

/// 【モード】のかたまりを読む。`cur` は「【モード】」のヘッダーの前に置く。
/// 能力の先頭（`parse_segment` のヘッダーのループ）でも、途中（`parse_body`：「【アクト】これを破壊。【モード】…」）でもよい。
/// どちらでもかたまりの残りはこのかたまりのものなので、`cur` は消費される。
/// `last` は追加の文の「それ」が指すもの。
pub(super) fn take_mode_block(
    cur: &mut Cur<'_>,
    ctx: &Ctx,
    vars: Vars,
    last: LastRef,
    trigger: Option<Trigger>,
    settles: bool,
    at_play: bool,
) -> Result<Option<ModeBlock>, Unread> {
    let mut probe = *cur;
    if probe.take_tag() != Some("モード") {
        return Ok(None);
    }
    let (count, rest) = take_option_sentence(&mut probe)?;
    // 条件付きの「1つを選ぶのではなくすべて。」：選択肢の前か後ろ。
    let (all_cond, rest) = take_mode_all(rest);
    let (extra_text, options_text) = split_option_block(&rest)?;
    let effects = parse_options(options_text, ctx, &vars, trigger, settles, at_play)?;
    let mut extra = Body::new(vars);
    extra.trigger = trigger;
    extra.settles = settles;
    extra.at_play = at_play;
    extra.set_last(last);
    let mut extra_cur = Cur::new(extra_text);
    parse_body(&mut extra_cur, ctx, &mut extra)?;
    if !extra.choices.is_empty() {
        return Err("a choice after the 【モード】 options".into());
    }
    probe.consume_all();
    *cur = probe;
    Ok(Some(ModeBlock {
        count,
        all_cond,
        effects,
        extra,
    }))
}

/// 【モード】の選択の回数。
/// 「…なら、1つを選ぶのではなくすべて。」は条件が成り立つときすべての選択肢を選ぶ（スクリプトは `Value::If(cond, n, 1)` と書く）。
pub(super) fn mode_choice_count(all_cond: Option<Cond>, count: u8, options: u8) -> Value {
    match all_cond {
        Some(cond) => Value::If(
            Box::new(cond),
            Box::new(Value::Const(i32::from(options))),
            Box::new(Value::Const(i32::from(count))),
        ),
        None => Value::Const(i32::from(count)),
    }
}

/// 「…。【ファンファーレ】と同じ能力が働く。」：後ろの参照が名指すトリガーと、その前のテキスト。
/// テキストを終える参照だけを分ける（途中の参照がどこで終わるかは文法では分からない）。呼び出し側はその前のテキストを能力自身の段として読む。
fn split_same_ability(text: &str) -> Option<(&str, TokenTrigger)> {
    let trimmed = text.trim_end();
    let before = trimmed
        .strip_suffix("と同じ能力が働く。")
        .or_else(|| trimmed.strip_suffix("と同じ能力が働く"))?;
    let start = before.rfind('【')?;
    let token = before[start + '【'.len_utf8()..].strip_suffix('】')?;
    Some((&text[..start], trigger_of_token(token)))
}

/// 【モード】の後の文（「1つを選んでその能力が働く。」など）→ （選ぶ選択肢の数、選択肢のかたまり）。
fn take_option_sentence<'a>(cur: &mut Cur<'a>) -> Result<(u8, &'a str), Unread> {
    let rest = cur.rest();
    for phrase in ["つを選んでその能力が働く。", "つを選ぶ。その能力が働く。"]
    {
        if let Some(end) = rest.find(phrase) {
            let count: u8 = rest[..end]
                .parse()
                .map_err(|_| "the 【モード】 count is not a number")?;
            let options = &rest[end + phrase.len()..];
            cur.eat(&rest[..end + phrase.len()]);
            return Ok((count, options));
        }
    }
    Err("【モード】 header not understood".into())
}

/// 「（1）…」「（2）…」の行のかたまりを分け、各選択肢をパースする。
pub(super) fn parse_options(
    text: &str,
    ctx: &Ctx,
    vars: &Vars,
    trigger: Option<Trigger>,
    settles: bool,
    at_play: bool,
) -> Result<Vec<Effect>, Unread> {
    let mut options: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let rest = line.strip_prefix('（').and_then(|l| {
            let end = l.find('）')?;
            let n: u8 = l[..end].parse().ok()?;
            Some((n, &l[end + '）'.len_utf8()..]))
        });
        match rest {
            Some((n, body)) => {
                let expected = options.len() + 1 + usize::from(current.is_some());
                if n as usize != expected {
                    return Err("option numbering is not 1, 2, …".into());
                }
                if let Some(prev) = current.take() {
                    options.push(prev);
                }
                current = Some(body.to_string());
            }
            None => {
                let Some(prev) = current.as_mut() else {
                    return Err("text before the first option".into());
                };
                prev.push('\n');
                prev.push_str(line);
            }
        }
    }
    if let Some(prev) = current.take() {
        options.push(prev);
    }
    if options.len() < 2 {
        return Err("fewer than two options".into());
    }
    let mut effects = Vec::new();
    for body in options {
        let mut cur = Cur::new(&body);
        let mut b = Body::new((*vars).clone());
        b.trigger = trigger;
        b.settles = settles;
        b.at_play = at_play;
        parse_body(&mut cur, ctx, &mut b)?;
        if !b.choices.is_empty() {
            return Err("an option chooses a target".into());
        }
        effects.push(b.assemble());
    }
    Ok(effects)
}

/// 能力全体にかかる条件を選択数にも反映する。
/// 条件が偽なら選択数を0にする。効果が選択対象以外にも働く場合は、効果自体も条件で囲む。
fn guard_choice_counts(choices: &mut [ChoiceSpec], cond: &Cond) {
    for choice in choices.iter_mut() {
        if matches!(&choice.count, Value::If(guarded, _, _) if guarded.as_ref() == cond) {
            continue;
        }
        let count = std::mem::replace(&mut choice.count, Value::Const(0));
        choice.count = Value::If(
            Box::new(cond.clone()),
            Box::new(count),
            Box::new(Value::Const(0)),
        );
    }
}

/// 条件節の選択と効果を `body` に追加する。
/// 選択枠の添え字を振り直さないため、同じ能力ですでに選択がある場合は処理しない。
pub(super) fn push_guarded(
    body: &mut Body,
    cond: Cond,
    mut inner_choices: Vec<ChoiceSpec>,
    inner_effect: Effect,
    changed_last: bool,
) -> Result<(), Unread> {
    if inner_choices.is_empty() {
        // 節の中身が「それ」の指す先を書いたなら、条件の外の「それ」はもうそのものを指さない。書いていなければ、条件を読む前の「それ」を保つ。
        // (card:11024110) は「…小さいなら、それは【必殺】を持つ。…大きいなら、それは【守護】を持つ。」。
        if changed_last {
            body.set_last(LastRef::None);
        }
        body.steps.push(Effect::If(cond, Box::new(inner_effect)));
        return Ok(());
    }
    if !body.choices.is_empty() {
        return Err("a choice after a choice inside a conditional clause".into());
    }
    guard_choice_counts(&mut inner_choices, &cond);
    body.set_last(LastRef::Chosen(0));
    let only_choice = inner_choices.len() == 1 && effect_only_uses_choice(&inner_effect, 0);
    body.choices = inner_choices;
    if only_choice {
        body.steps.push(inner_effect);
    } else {
        body.steps.push(Effect::If(cond, Box::new(inner_effect)));
    }
    Ok(())
}

/// 条件は能力の効果を囲む。対象の選択だけに掛かる条件は、選択の回数になる（`If(cond, n, 0)`。スクリプトの普通の書き方）。
fn wrap_conditions(mut conds: Vec<Cond>, mut effect: Effect, choices: &mut [ChoiceSpec]) -> Effect {
    if conds.is_empty() {
        return effect;
    }
    if !choices.is_empty() {
        for cond in &conds {
            guard_choice_counts(choices, cond);
        }
        if conds.len() == 1 && choices.len() == 1 && effect_only_uses_choice(&effect, 0) {
            return effect;
        }
    }
    for cond in conds.drain(..).rev() {
        effect = Effect::If(cond, Box::new(effect));
    }
    effect
}

/// 効果が指定した選択枠だけを対象とするか。
fn effect_only_uses_choice(effect: &Effect, slot: usize) -> bool {
    let only = |target: &Target| matches!(target, Target::Chosen(s) if *s == slot);
    match effect {
        Effect::Damage(t, _) | Effect::Destroy(t) | Effect::Banish(t) | Effect::ReturnToHand(t) => {
            only(t)
        }
        Effect::Buff(t, _, _) | Effect::Heal(t, _) | Effect::HealToFull(t) => only(t),
        Effect::BuffX(t, _, _) | Effect::Grant(t, _) | Effect::Lose(t, _) => only(t),
        Effect::ModifyCost(t, _) | Effect::SetCost(t, _) => only(t),
        Effect::Discard(s) => *s == slot,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parts::*;
    use crate::parse::test_support::*;
    use crate::parse::*;
    use std::collections::HashMap;

    /// 【進化時】「…1枚を選ぶ。それを消滅。」の能力（選択の枠1つ）。
    fn an_evolve_ability_that_banishes_the_choice() -> Ability {
        let mut ability = Ability::new(Trigger::Evolve, Effect::Banish(Target::Chosen(0)));
        ability.choices.push(ChoiceSpec {
            filter: ChoiceFilter::EnemyFollowerLifeAtMost(3),
            count: Value::Const(1),
        });
        ability
    }

    #[test]
    fn a_transform_of_a_hand_card_uses_transform_this() {
        // 【スペルブースト時】は手札にある間働くので、「これは…に変身する」はカード自身が新しいカードになる。
        let names = Names {
            cards: HashMap::from([("試験用の変身先".to_string(), CardId::new(5550001))]),
            ..Default::default()
        };
        let text = "Xは2から始まる。\n【スペルブースト時】これのXを+3する。その後、Xが7以上なら、これは『試験用の変身先』に変身する。";
        let abilities = abilities(text, &names, CardKind::Spell);
        assert_eq!(abilities.len(), 1);
        assert_eq!(abilities[0].trigger, Trigger::spellboosted());
        // Xを増やしてから条件を判定するため、「その後、」に続く条件を `Afterwards` で包む [rule:resolve.afterwards]。
        assert_eq!(
            abilities[0].effect,
            Effect::Seq(vec![
                Effect::RaiseX(3),
                Effect::Afterwards(Box::new(Effect::If(
                    Cond::XRaisedAtLeast(5),
                    Box::new(Effect::TransformThis(CardId::new(5550001))),
                ))),
            ])
        );
    }

    /// 文面の「Xがn以上」は初期値を含むので、増加分の条件は初期値を引いた数になる [rule:spellboost.x-raised]。
    /// 数だけを繰り返す後の条件も同じ。
    #[test]
    fn a_threshold_of_x_leaves_out_the_starting_value() {
        let text = "Xは2から始まる。\n【スペルブースト時】これのXを+3する。\n<hr>自分のデッキから1枚を引く。Xが6以上なら、自分のリーダーを3回復。9以上なら、自分のPPを1回復。";
        let abilities = abilities(text, &Names::default(), CardKind::Spell);
        assert_eq!(abilities.len(), 2);
        assert_eq!(
            abilities[1].effect,
            Effect::Seq(vec![
                Effect::Draw(1.into()),
                Effect::If(
                    Cond::XRaisedAtLeast(4),
                    Box::new(Effect::Heal(Target::OwnLeader, 3.into())),
                ),
                Effect::If(
                    Cond::XRaisedAtLeast(7),
                    Box::new(Effect::RecoverPp(1.into())),
                ),
            ])
        );
    }

    #[test]
    fn a_super_evolve_line_that_replaces_the_choice_begins_an_ability() {
        // 【超進化時】で選択を「すべて」に置き換える見出しの行は、前の能力の選択を空にする条件を残し、置き換えた効果（すべてを消滅）を新しい能力にする。
        let names = Names::default();
        let ctx = Ctx::new(&names, CardKind::Follower);
        let markup = Markup::parse("<sev>【超進化時】1つを選ぶのではなくすべて。</sev>");
        let chunks = ability_chunks(&markup.segments[0], &ctx);
        assert_eq!(chunks.len(), 1);
        let mut previous = an_evolve_ability_that_banishes_the_choice();
        let heading = play_mode_heading(&chunks[0]).expect("a super evolve heading");
        let modification = apply_play_mode_modification(
            &chunks[0],
            heading,
            &mut previous,
            LastRef::Chosen(0),
            &ctx,
            Vars::default(),
        )
        .expect("the replacement is read");
        assert!(matches!(
            modification,
            Modification::Split(Effect::Banish(Target::EnemyFollowersLifeAtMost(3)))
        ));
        assert_eq!(previous.effect, Effect::Banish(Target::Chosen(0)));
        assert_eq!(
            previous.choices[0].count,
            Value::when(Cond::SuperEvolving, 0, 1)
        );
    }

    #[test]
    fn an_enhance_line_that_replaces_a_count_stays_in_the_ability() {
        // 「…2枚を自分の場に出す。\n【エンハンス_4】2枚ではなく4枚。」：見出しの行は前の文の枚数の置き換えだけなので、能力は増えない。
        let names = Names::default();
        let ctx = Ctx::new(&names, CardKind::Follower);
        let markup = Markup::parse(
            "『試験用のカード』2枚を自分の場に出す。\n【エンハンス_4】2枚ではなく4枚。",
        );
        let chunks = ability_chunks(&markup.segments[0], &ctx);
        assert_eq!(chunks.len(), 2, "{chunks:?}");
        let mut previous = Ability::new(
            Trigger::Fanfare,
            Effect::Summon(CardId::new(5550002), Value::Const(2)),
        );
        let heading = play_mode_heading(&chunks[1]).expect("an enhance heading");
        let modification = apply_play_mode_modification(
            &chunks[1],
            heading,
            &mut previous,
            LastRef::Summoned,
            &ctx,
            Vars::default(),
        )
        .expect("the replacement is read");
        assert!(matches!(modification, Modification::Folded));
        assert_eq!(
            previous.effect,
            Effect::Summon(CardId::new(5550002), Value::when(Cond::Enhanced(4), 4, 2))
        );
    }

    #[test]
    fn an_enhance_line_with_its_own_sentence_is_not_a_boundary() {
        // 「…\n【エンハンス_6】それは【守護】を持つ。」：置き換えではなく効果を持つ行は、前の文に続く条件として読む（能力は増えない）。
        let names = Names::default();
        let ctx = Ctx::new(&names, CardKind::Follower);
        let markup = Markup::parse(
            "【ファンファーレ】『試験用のカード』1枚を自分の場に出す。\n【エンハンス_6】それは【守護】を持つ。",
        );
        assert_eq!(ability_chunks(&markup.segments[0], &ctx).len(), 1);
    }

    #[test]
    fn a_mode_header_in_the_middle_of_the_body() {
        // 【アクト】の後、ヘッダーより前に読んだ段は選択肢の前に残る。
        let head = [
            "【アクト】",
            "これを破壊。",
            "【モード】",
            "1つを選んでその能力が働く。",
            "\n（1）",
        ]
        .concat();
        let text = format!("{head}{}\n（2）自分のリーダーを2回復。", draw("1"));
        let parsed = abilities(&text, &Names::default(), CardKind::Amulet);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].trigger, Trigger::Engage(0));
        assert_eq!(
            parsed[0].effect,
            Effect::Seq(vec![
                Effect::Destroy(Target::This),
                Effect::Modes(vec![
                    Effect::Draw(1.into()),
                    Effect::Heal(Target::OwnLeader, 2.into())
                ]),
            ])
        );
        assert_eq!(
            parsed[0].choices,
            vec![ChoiceSpec {
                filter: ChoiceFilter::Mode(2),
                count: Value::Const(1),
            }]
        );
    }

    #[test]
    fn the_text_after_the_mode_header_works_after_the_chosen_option() {
        // 選んだ選択肢が「その能力が働く。」の文の位置で働き、ヘッダーと選択肢の間の文はその後に続く。文はどのカードの写しでもない作り物の文。
        let text = "【ファンファーレ】【モード】1つを選ぶ。その能力が働く。自分のリーダーを3回復。\n（1）自分のデッキから2枚を引く。\n（2）相手のリーダーに2ダメージ。";
        let parsed = abilities(text, &Names::default(), CardKind::Follower);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].trigger, Trigger::Fanfare);
        assert_eq!(
            parsed[0].effect,
            Effect::Seq(vec![
                Effect::Modes(vec![
                    Effect::Draw(2.into()),
                    Effect::Damage(Target::EnemyLeader, 2.into()),
                ]),
                Effect::Heal(Target::OwnLeader, 3.into()),
            ])
        );
    }

    #[test]
    fn a_same_ability_reference_after_an_effect() {
        // 【アクト】の段の後で別のトリガーの能力を指す参照。参照は能力を終えるので、その前の文を先に読む。
        let text = ["これを破壊。", "【ファンファーレ】", "と同じ能力が働く。"].concat();
        let (prefix, source) = split_same_ability(&text).expect("the reference is split");
        assert_eq!(prefix, "これを破壊。");
        assert!(matches!(source, TokenTrigger::Trigger(Trigger::Fanfare)));
        // テキストの途中の文は参照ではない（`None`）。
        assert!(
            split_same_ability(
                &[
                    "【ファンファーレ】",
                    "と同じ能力が働く。",
                    "その後、1枚を引く。"
                ]
                .concat()
            )
            .is_none()
        );
    }

    #[test]
    fn a_second_trigger_sentence_begins_a_new_ability() {
        // 1つの `<hr>` の区切りが、それぞれのトリガーの2つの能力を持つことがある。
        let healed = [OWN, LEADER, GA, "回復した", WHEN].concat();
        let text = format!(
            "自分のターン開始時、自分のリーダーに3ダメージ。\n{healed}{ONCE_PER_TURN}自分のリーダーに3ダメージ。"
        );
        let card = card_abilities(&text, &Names::default(), CardKind::Crest);
        assert_eq!(card.len(), 2, "{card:?}");
        assert_eq!(
            card[0].trigger,
            Trigger::On(
                Watch::on(Event::TurnStart(TurnSide::Own))
                    .by(Actor::Nobody)
                    .at(Zone::FIELD)
            )
        );
        assert_eq!(
            card[1].trigger,
            Trigger::On(
                Watch::on(Event::LeaderHealed)
                    .by(Actor::Ally)
                    .at(Zone::FIELD)
            )
        );
        assert_eq!(
            card[1].effect,
            Effect::OncePerTurn(Box::new(Effect::Damage(Target::OwnLeader, 3.into())))
        );
    }

    #[test]
    fn a_mode_option_keeps_the_banished_watcher() {
        // 【モード】の選択肢も能力のトリガーを受け継ぐので、消滅の見張りの選択肢は消滅したフォロワーのコピーを読む。
        let text = "相手のフォロワーが場で消滅したとき、【モード】1つを選んでその能力が働く。\n（1）それのコピー1枚を自分の場に出す。\n（2）自分のリーダーを2回復。";
        let card = abilities(text, &Names::default(), CardKind::Amulet);
        assert_eq!(card.len(), 1, "{text}");
        assert_eq!(
            card[0].effect,
            Effect::Modes(vec![
                Effect::CopyBanishedToBoard,
                Effect::Heal(Target::OwnLeader, 2.into()),
            ]),
            "{text}"
        );
    }

    #[test]
    fn the_sigil_heading_is_a_printed_property() {
        // 「【土の印】」「【証拠】」だけの区切りはアミュレットのタイプの見出しで、能力ではない。
        let no_names = Names::default();
        let ctx = Ctx::new(&no_names, CardKind::Amulet);
        for heading in ["【土の印】", "【証拠】"] {
            let markup = Markup::parse(heading);
            let vars = scan_x(heading, &ctx);
            let chunk = ability_chunks(&markup.segments[0], &ctx)
                .into_iter()
                .next()
                .expect("one chunk");
            assert!(matches!(
                parse_segment(&chunk, &ctx, vars),
                Ok(SegmentParse::None)
            ));
        }
        // 知らない見出しは未読のまま（成功にしない）。
        let markup = Markup::parse("【とんでもない見出し】");
        let chunk = ability_chunks(&markup.segments[0], &ctx)
            .into_iter()
            .next()
            .expect("one chunk");
        assert!(parse_segment(&chunk, &ctx, Vars::default()).is_err());
    }
}
