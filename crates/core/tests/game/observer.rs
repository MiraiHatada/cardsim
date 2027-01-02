//! テストで比較する対局の経過と観測者別の盤面・記録を書き出す。
//! 観測者向けの出力はその観測者に見える情報に限り、個体IDは出現順の番号に置き換える。

use std::collections::BTreeMap;
use std::fmt::Write as _;

use cardsim_core::card::{CardDb, CardId, CardKind, Class, Keywords, SigilKind, Tribes};
use cardsim_core::effect::{CardFilter, ChoiceFilter, FusionFilter, Value};

use cardsim_core::moments::{AttackTarget, Moment, ViewEvent};
use cardsim_core::state::{
    Crest, Evolution, Game, HandOrigin, InstanceId, Player, ReserveMutation, ReserveState,
    ReserveZone, Seat, Unit,
};
use cardsim_core::trace::{
    DrawFilter, DrawMethod, EnterSource, Event, GroupRef, HandPublic, Latent, LeaveTo, Picker,
    PublicPlay, RandomClass, SeatSet, Selector, Trace,
};
use cardsim_core::{EvolutionKind, EvolutionMethod, RandomValue};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Observer(Seat),
}

#[derive(Default)]
pub struct Numbers {
    ids: BTreeMap<InstanceId, u32>,
    groups: BTreeMap<GroupRef, u32>,
    next_id: u32,
    next_group: u32,
}

impl Numbers {
    pub fn new() -> Self {
        Self::default()
    }

    fn id(&mut self, id: InstanceId) -> String {
        if id == InstanceId::NONE {
            return "none".to_string();
        }
        if id == InstanceId::HAND_COPY {
            return "hand-copy".to_string();
        }
        let next = &mut self.next_id;
        let value = *self.ids.entry(id).or_insert_with(|| {
            let value = *next;
            *next += 1;
            value
        });
        format!("u{value}")
    }

    fn ids(&mut self, ids: &[InstanceId]) -> String {
        ids.iter()
            .map(|&id| self.id(id))
            .collect::<Vec<_>>()
            .join(",")
    }

    fn group(&mut self, group: GroupRef) -> String {
        let next = &mut self.next_group;
        let value = *self.groups.entry(group).or_insert_with(|| {
            let value = *next;
            *next += 1;
            value
        });
        format!("g{value}")
    }
}

pub fn seat_name(seat: Seat) -> &'static str {
    match seat {
        Seat::First => "First",
        Seat::Second => "Second",
    }
}

fn seats(seats: SeatSet) -> String {
    let mut out = Vec::new();
    if seats.contains(Seat::First) {
        out.push("First");
    }
    if seats.contains(Seat::Second) {
        out.push("Second");
    }
    if out.is_empty() {
        "none".to_string()
    } else {
        out.join("|")
    }
}

fn kind_name(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Follower => "Follower",
        CardKind::Spell => "Spell",
        CardKind::Amulet => "Amulet",
        CardKind::Crest => "Crest",
    }
}

fn class_name(class: Class) -> &'static str {
    match class {
        Class::Neutral => "Neutral",
        Class::Forest => "Forest",
        Class::Sword => "Sword",
        Class::Rune => "Rune",
        Class::Dragon => "Dragon",
        Class::Abyss => "Abyss",
        Class::Haven => "Haven",
        Class::Portal => "Portal",
    }
}

fn evolution_name(evolution: Evolution) -> &'static str {
    match evolution {
        Evolution::None => "none",
        Evolution::Evolved => "evolved",
        Evolution::SuperEvolved => "super",
    }
}

fn sigil_name(kind: SigilKind) -> &'static str {
    match kind {
        SigilKind::EarthSigil => "EarthSigil",
        SigilKind::Clue => "Clue",
    }
}

fn keyword_flags(keywords: Keywords) -> String {
    let flags = [
        (Keywords::WARD, "ward"),
        (Keywords::STORM, "storm"),
        (Keywords::RUSH, "rush"),
        (Keywords::BANE, "bane"),
        (Keywords::DRAIN, "drain"),
        (Keywords::AMBUSH, "ambush"),
        (Keywords::INTIMIDATE, "intimidate"),
        (Keywords::AURA, "aura"),
        (Keywords::BARRIER, "barrier"),
    ];
    let mut out = Vec::new();
    for (flag, name) in flags {
        if keywords.contains(flag) {
            out.push(name);
        }
    }
    if out.is_empty() {
        "none".to_string()
    } else {
        out.join("|")
    }
}

fn tribe_name(tribes: Tribes) -> String {
    let named = [
        (Tribes::OFFICER, "Officer"),
        (Tribes::LUMINOUS, "Luminous"),
        (Tribes::LEVIN, "Levin"),
        (Tribes::PIXIE, "Pixie"),
        (Tribes::DEPARTED, "Departed"),
        (Tribes::EARTH_SIGIL, "EarthSigil"),
        (Tribes::ARTIFACT, "Artifact"),
        (Tribes::PUPPETRY, "Puppetry"),
        (Tribes::MARINE, "Marine"),
        (Tribes::LOOT, "Loot"),
        (Tribes::ENCROACHER, "Encroacher"),
        (Tribes::CLUE, "Clue"),
    ];
    if tribes == Tribes::NONE {
        return "none".to_string();
    }
    for (value, name) in named {
        if tribes == value {
            return name.to_string();
        }
    }
    "other".to_string()
}

fn zone_name(zone: ReserveZone) -> &'static str {
    match zone {
        ReserveZone::Hand => "Hand",
        ReserveZone::Deck => "Deck",
    }
}

fn class_opt(class: Option<Class>) -> String {
    class.map_or_else(|| "none".to_string(), |class| class_name(class).to_string())
}

fn kind_opt(kind: Option<CardKind>) -> String {
    kind.map_or_else(|| "none".to_string(), |kind| kind_name(kind).to_string())
}

fn card_opt(card: Option<CardId>) -> String {
    card.map_or_else(|| "none".to_string(), |c| c.to_string())
}

fn cost_opt(cost: Option<u8>) -> String {
    cost.map_or_else(|| "none".to_string(), |c| c.to_string())
}

fn render_value(value: &Value, numbers: &mut Numbers) -> String {
    match value {
        Value::Const(n) => format!("Const({n})"),
        Value::DiscardedCost => "DiscardedCost".to_string(),
        Value::ThisCost => "ThisCost".to_string(),
        Value::AllyFollowerCount => "AllyFollowerCount".to_string(),
        Value::AllFollowerCount => "AllFollowerCount".to_string(),
        Value::AddedCost => "AddedCost".to_string(),
        Value::LastHealed => "LastHealed".to_string(),
        Value::Combo => "Combo".to_string(),
        Value::ThisAtk => "ThisAtk".to_string(),
        Value::ThisLife => "ThisLife".to_string(),
        Value::OtherAllyFollowerCount => "OtherAllyFollowerCount".to_string(),
        Value::ArtifactKinds => "ArtifactKinds".to_string(),
        Value::FusedCost => "FusedCost".to_string(),
        Value::FusedKinds => "FusedKinds".to_string(),
        Value::AllyWardFollowerCount => "AllyWardFollowerCount".to_string(),
        Value::HandAmuletCount => "HandAmuletCount".to_string(),
        Value::ReturnedCount => "ReturnedCount".to_string(),
        Value::XFrom(n) => format!("XFrom({n})"),
        Value::AllySigils(kind) => format!("AllySigils({})", sigil_name(*kind)),
        Value::EnteredThisBattleNamed(card) => format!("EnteredThisBattleNamed({card})"),
        Value::FaithSplit(index) => format!("FaithSplit({index})"),
        Value::EnemyMinusAllyFollowerCount => "EnemyMinusAllyFollowerCount".to_string(),
        Value::ChosenAttack(index) => format!("ChosenAttack({index})"),
        Value::AllyFollowersOfOriginalCostAtLeast(cost) => {
            format!("AllyFollowersOfOriginalCostAtLeast({cost})")
        }
        Value::Neg(inner) => format!("Neg({})", render_value(inner, numbers)),
        Value::If(_, then, otherwise) => format!(
            "If({},{})",
            render_value(then, numbers),
            render_value(otherwise, numbers)
        ),
        Value::HandCount(filter) => format!("HandCount({})", render_card_filter(filter, numbers)),
        Value::AllyFollowerCountOfTribe(tribes) => {
            format!("AllyFollowerCountOfTribe({})", tribe_name(*tribes))
        }
        Value::OtherAllyCardCount => "OtherAllyCardCount".to_string(),
        Value::CrestCount => "CrestCount".to_string(),
        Value::DestroyedCount => "DestroyedCount".to_string(),
        Value::ChosenLife(index) => format!("ChosenLife({index})"),
        Value::DestroyedTribeAtkThisTurn(tribes) => {
            format!("DestroyedTribeAtkThisTurn({})", tribe_name(*tribes))
        }
        Value::DestroyedTribeLifeThisTurn(tribes) => {
            format!("DestroyedTribeLifeThisTurn({})", tribe_name(*tribes))
        }
        Value::DeckBanishedCount => "DeckBanishedCount".to_string(),
        Value::DiscardedCount => "DiscardedCount".to_string(),
        Value::EnemyLeaderMissingLife => "EnemyLeaderMissingLife".to_string(),
        Value::ThisCountdown => "ThisCountdown".to_string(),
    }
}

fn render_card_filter(filter: &CardFilter, numbers: &mut Numbers) -> String {
    format!(
        "Filter(kind={},class={},tribe={},min_cost={},max_cost={},cost={},card={},kw={},life={},fusion={},min_orig={},max_orig={},cost_in={:?})",
        kind_opt(filter.kind),
        class_opt(filter.class),
        tribe_name(filter.tribe),
        cost_opt(filter.min_cost),
        cost_opt(filter.max_cost),
        filter
            .cost
            .as_deref()
            .map_or_else(|| "none".to_string(), |v| render_value(v, numbers)),
        card_opt(filter.card),
        keyword_flags(filter.keywords),
        cost_opt(filter.life),
        filter.fusion,
        cost_opt(filter.min_original_cost),
        cost_opt(filter.max_original_cost),
        filter.cost_in,
    )
}

fn render_fusion_filter(filter: &FusionFilter, _numbers: &mut Numbers) -> String {
    match filter {
        FusionFilter::Kind { kind, class, tribe } => format!(
            "Kind(kind={},class={},tribe={})",
            kind_opt(*kind),
            class_opt(*class),
            tribe_name(*tribe)
        ),
        FusionFilter::Names(a, b) => format!("Names({a},{b})"),
    }
}

fn render_choice_filter(filter: &ChoiceFilter, numbers: &mut Numbers) -> String {
    match filter {
        ChoiceFilter::EnemyFollower => "EnemyFollower".to_string(),
        ChoiceFilter::EnemyFollowerOrLeader => "EnemyFollowerOrLeader".to_string(),
        ChoiceFilter::OtherAllyFollower => "OtherAllyFollower".to_string(),
        ChoiceFilter::AllyHandFollower => "AllyHandFollower".to_string(),
        ChoiceFilter::AllyHandCard => "AllyHandCard".to_string(),
        ChoiceFilter::AllyHandSpell => "AllyHandSpell".to_string(),
        ChoiceFilter::AllyHandSpellboost => "AllyHandSpellboost".to_string(),
        ChoiceFilter::AllyFollower => "AllyFollower".to_string(),
        ChoiceFilter::AllyCard => "AllyCard".to_string(),
        ChoiceFilter::BoardCard => "BoardCard".to_string(),
        ChoiceFilter::EnemyFollowerLifeAtMost(life) => format!("EnemyFollowerLifeAtMost({life})"),
        ChoiceFilter::EnemyDamagedFollower => "EnemyDamagedFollower".to_string(),
        ChoiceFilter::OtherAllyUnevolvedFollower => "OtherAllyUnevolvedFollower".to_string(),
        ChoiceFilter::AllyFollowerNamed(card) => format!("AllyFollowerNamed({card})"),
        ChoiceFilter::AllyFollowerOfTribe(tribes) => {
            format!("AllyFollowerOfTribe({})", tribe_name(*tribes))
        }
        ChoiceFilter::AllyHandFollowerOfTribe { tribe, max_cost } => format!(
            "AllyHandFollowerOfTribe(tribe={},max_cost={})",
            tribe_name(*tribe),
            cost_opt(*max_cost)
        ),
        ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(cost) => {
            format!("AllyFollowerOfOriginalCostAtLeast({cost})")
        }
        ChoiceFilter::OtherFollower => "OtherFollower".to_string(),
        ChoiceFilter::FusionMaterial(filter) => {
            format!("FusionMaterial({})", render_fusion_filter(filter, numbers))
        }
        ChoiceFilter::Mode(n) => format!("Mode({n})"),
        ChoiceFilter::AllyHandAmulet => "AllyHandAmulet".to_string(),
        ChoiceFilter::EnemyBoardCard => "EnemyBoardCard".to_string(),
        ChoiceFilter::BoardFollower => "BoardFollower".to_string(),
        ChoiceFilter::EnemySuperEvolvedFollower => "EnemySuperEvolvedFollower".to_string(),
        ChoiceFilter::EnemyFollowerAtkAtMost(atk) => format!("EnemyFollowerAtkAtMost({atk})"),
        ChoiceFilter::AllyFollowerWithKeyword(keywords) => {
            format!("AllyFollowerWithKeyword({})", keyword_flags(*keywords))
        }
    }
}

fn render_selector(selector: &Selector, numbers: &mut Numbers) -> String {
    match selector {
        Selector::Zone {
            seat,
            zone,
            filter,
            narrow,
        } => format!(
            "Zone(seat={},zone={},{},{narrow:?})",
            seat_name(*seat),
            zone_name(*zone),
            render_card_filter(filter, numbers)
        ),
        Selector::Choice {
            seat,
            zone,
            filter,
            exclude,
        } => {
            let exclude = exclude
                .iter()
                .map(|s| render_selector(s, numbers))
                .collect::<Vec<_>>()
                .join(";");
            format!(
                "Choice(seat={},zone={},{},exclude=[{}])",
                seat_name(*seat),
                zone_name(*zone),
                render_choice_filter(filter, numbers),
                exclude
            )
        }
        Selector::Group(group) => format!("Group({})", numbers.group(*group)),
        Selector::Element { group, index } => {
            format!("Element({},{index})", numbers.group(*group))
        }
        Selector::FuseTarget { seat, card, turn } => {
            format!(
                "FuseTarget(seat={},card={card},turn={turn})",
                seat_name(*seat)
            )
        }
    }
}

fn reveal<T>(
    latent: &Latent<T>,
    view: ViewMode,
    numbers: &mut Numbers,
    f: impl FnOnce(&mut Numbers, &T) -> String,
) -> String {
    match view {
        ViewMode::Observer(observer) if latent.known_to.contains(observer) => {
            f(numbers, &latent.truth)
        }
        ViewMode::Observer(_) => "<hidden>".to_string(),
    }
}

fn reveal_ids(latent: &Latent<Vec<InstanceId>>, view: ViewMode, numbers: &mut Numbers) -> String {
    match view {
        ViewMode::Observer(observer) if latent.known_to.contains(observer) => {
            numbers.ids(&latent.truth)
        }
        ViewMode::Observer(_) => "<hidden>".to_string(),
    }
}

fn render_public_play(play: &PublicPlay, _numbers: &mut Numbers) -> String {
    let entry = match &play.entry {
        Some(entry) => format!(
            "entry(atk={},life={},kw={},granted=[{}])",
            entry.atk,
            entry.life,
            keyword_flags(entry.keywords),
            entry
                .granted
                .iter()
                .map(|(card, ability)| format!("{card}:{ability}"))
                .collect::<Vec<_>>()
                .join(",")
        ),
        None => "entry=none".to_string(),
    };
    format!(
        "Played(paid={},enhance={},played_as={},{})",
        play.paid,
        play.enhance,
        card_opt(play.played_as),
        entry
    )
}

fn render_draw_filter(filter: &DrawFilter, numbers: &mut Numbers) -> String {
    let shown: Vec<String> = filter
        .alternatives()
        .map(|f| render_card_filter(f, numbers))
        .collect();
    shown.join(" or ")
}

fn render_draw_method(method: &DrawMethod, numbers: &mut Numbers) -> String {
    match method {
        DrawMethod::Any => "none".to_string(),
        DrawMethod::Matching(filter) => render_draw_filter(filter, numbers),
        DrawMethod::HighestCost(filter) => {
            format!("highest {}", render_draw_filter(filter, numbers))
        }
    }
}

fn render_enter_source(
    source: &EnterSource,
    cards: &Latent<Vec<InstanceId>>,
    view: ViewMode,
    numbers: &mut Numbers,
) -> String {
    match source {
        EnterSource::Initial { card } => format!(
            "Initial({})",
            reveal(card, view, numbers, |_, c| c.to_string())
        ),
        EnterSource::Generated { card } => match view {
            ViewMode::Observer(observer) if !cards.known_to.contains(observer) => {
                "Generated(<hidden>)".to_string()
            }
            ViewMode::Observer(_) => format!("Generated({card})"),
        },
        EnterSource::Drawn { method } => {
            format!("Drawn({})", render_draw_method(method, numbers))
        }
        EnterSource::CopyOf { from, of } => format!(
            "CopyOf(from={},of=[{}])",
            render_selector(from, numbers),
            reveal_ids(of, view, numbers)
        ),
        EnterSource::Moved { from } => format!("Moved({})", zone_name(*from)),
        EnterSource::Returned { card } => format!("Returned({card})"),
    }
}

fn render_hand_origin(
    origin: &HandOrigin,
    controller: Seat,
    view: ViewMode,
    numbers: &mut Numbers,
) -> String {
    let knows = match view {
        ViewMode::Observer(observer) => controller == observer,
    };
    match origin {
        HandOrigin::AllyAmuletEngaged { card, .. } => format!("AllyAmuletEngaged({card})"),
        HandOrigin::AllyEvolved {
            kind,
            method,
            card,
            tribes,
            keywords,
            ..
        } => {
            format!(
                "AllyEvolved(super={},method={},card={card},tribes={tribes:?},keywords={})",
                *kind == EvolutionKind::SuperEvolved,
                evolution_method_name(*method),
                keyword_flags(*keywords)
            )
        }
        HandOrigin::EnemySuperEvolved {
            method,
            card,
            tribes,
            keywords,
            ..
        } => {
            format!(
                "EnemySuperEvolved(method={},card={card},tribes={tribes:?},keywords={})",
                evolution_method_name(*method),
                keyword_flags(*keywords)
            )
        }
        HandOrigin::CardEnters {
            entered,
            tribes,
            keywords,
            super_evolved,
        } => {
            format!(
                "CardEnters({entered},tribes={tribes:?},keywords={},super={super_evolved})",
                keyword_flags(*keywords)
            )
        }
        HandOrigin::AllyFollowerLeft => "AllyFollowerLeft".to_string(),
        HandOrigin::CardPlayed { played } => {
            let cost_changed = if knows {
                played
                    .cost_changed_follower
                    .map_or_else(|| "<hidden>".to_string(), |value| value.to_string())
            } else {
                "<hidden>".to_string()
            };
            format!(
                "CardPlayed(card={},enhanced={},loot={},cost_changed_follower={cost_changed},same_cost_on_board={},keywords={})",
                played.card,
                played.enhanced,
                played.loot,
                played.same_cost_on_board,
                keyword_flags(played.keywords)
            )
        }
        HandOrigin::EarthRite => "EarthRite".to_string(),
        HandOrigin::OwnTurnEnd { settled } => {
            let settled_text = if knows {
                settled
                    .iter()
                    .map(|((id, ability), values)| {
                        format!(
                            "({},{ability}:{})",
                            numbers.id(*id),
                            values
                                .iter()
                                .map(|v| if *v { "1" } else { "0" })
                                .collect::<String>()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            } else {
                String::new()
            };
            format!("OwnTurnEnd(settled=[{settled_text}])")
        }
        HandOrigin::Drawn {
            card,
            cost,
            keywords,
        } => {
            if knows {
                format!(
                    "Drawn(card={},cost={},keywords={})",
                    card.map_or_else(|| "none".to_string(), |c| c.to_string()),
                    cost.map_or_else(|| "none".to_string(), |c| c.to_string()),
                    keyword_flags(*keywords)
                )
            } else {
                "Drawn".to_string()
            }
        }
        HandOrigin::Spellboosted => "Spellboosted".to_string(),
    }
}

fn render_hand_public(public: HandPublic) -> String {
    format!(
        "HandPublic(life={},combo={},active={})",
        public.leader_life,
        public.combo,
        public.active.map_or("none", seat_name)
    )
}

fn render_reserve_state(state: &ReserveState, _numbers: &mut Numbers) -> String {
    let fused = state.fused.len();
    format!(
        "State(atk={},life={},cost={},cost_first={},cost_second={},kw={},evolutions={},spellboosts={},x_raised={},fused={})",
        state.atk_mod,
        state.life_mod,
        state.cost.permanent(),
        state.cost.until(Seat::First),
        state.cost.until(Seat::Second),
        keyword_flags(state.keywords),
        state.evolutions_seen,
        state.spellboosts,
        state.x_raised,
        fused
    )
}

fn render_random_value(value: &RandomValue, _view: ViewMode, numbers: &mut Numbers) -> String {
    match value {
        RandomValue::DeckCard { seat, card, state } => {
            let state = state.as_deref().map_or_else(
                || "none".to_string(),
                |state| render_reserve_state(state, numbers),
            );
            format!(
                "DeckCard(seat={},card={card},state={state})",
                seat_name(*seat)
            )
        }
        RandomValue::DeckOut { seat, bottom } => {
            format!("DeckOut(seat={},bottom={bottom:?})", seat_name(*seat))
        }
        RandomValue::Card(card) => format!("Card({card})"),
        RandomValue::HandCard {
            seat,
            position,
            card,
        } => format!(
            "HandCard(seat={},position={position},card={card})",
            seat_name(*seat)
        ),
        RandomValue::Unit {
            seat,
            position,
            card,
        } => format!(
            "Unit(seat={},position={position},card={card})",
            seat_name(*seat)
        ),
        RandomValue::Leader(seat) => format!("Leader({})", seat_name(*seat)),
        RandomValue::Choice(index) => format!("Choice({index})"),
        RandomValue::Faith(index) => format!("Faith({index})"),
        RandomValue::UnseenDeckCard { .. } | RandomValue::UnseenHandCard { .. } => {
            unreachable!("an observed game has no unseen card")
        }
    }
}

fn render_reserve_mutation(
    mutation: &ReserveMutation,
    view: ViewMode,
    _numbers: &mut Numbers,
) -> String {
    match mutation {
        ReserveMutation::Buff { atk, life } => format!("Buff(atk={atk},life={life})"),
        ReserveMutation::SwapStats => "SwapStats".to_string(),
        ReserveMutation::SetCost(cost) => format!("SetCost({cost})"),
        ReserveMutation::AddCost(delta) => format!("AddCost({delta})"),
        ReserveMutation::SetCostUntil { n, seat } => {
            format!("SetCostUntil(n={n},seat={})", seat_name(*seat))
        }
        ReserveMutation::AddCostUntil { n, seat } => {
            format!("AddCostUntil(n={n},seat={})", seat_name(*seat))
        }
        ReserveMutation::HalveDeckCost => "HalveDeckCost".to_string(),
        ReserveMutation::AddDeckCost(delta) => format!("AddDeckCost({delta})"),
        ReserveMutation::SetDeckCost(n) => format!("SetDeckCost({n})"),
        ReserveMutation::EnterHandFromDeck => "EnterHandFromDeck".to_string(),
        ReserveMutation::GrantKeywords(keywords) => {
            format!("GrantKeywords({})", keyword_flags(*keywords))
        }
        ReserveMutation::GrantText { card, ability } => {
            format!("GrantText(card={card},ability={ability})")
        }
        ReserveMutation::LoseLastWords => "LoseLastWords".to_string(),
        ReserveMutation::AddEvolutions(n) => format!("AddEvolutions({n})"),
        ReserveMutation::AddSpellboosts(n) => format!("AddSpellboosts({n})"),
        ReserveMutation::RaiseX(n) => format!("RaiseX({n})"),
        ReserveMutation::Fuse { turn, .. } => match view {
            ViewMode::Observer(_) => format!("Fuse(materials=<hidden>,turn={turn})"),
        },
        ReserveMutation::Expire { seat } => format!("Expire(seat={})", seat_name(*seat)),
    }
}

fn render_event(event: &Event, view: ViewMode, numbers: &mut Numbers) -> String {
    match event {
        Event::Enter {
            group,
            seat,
            zone,
            at,
            source,
            cards,
        } => {
            let cards_text = match view {
                ViewMode::Observer(observer) if cards.known_to.contains(observer) => {
                    format!("[{}]", numbers.ids(&cards.truth))
                }
                ViewMode::Observer(_) => format!("<hidden> len={}", cards.truth.len()),
            };
            format!(
                "Enter(group={},seat={},zone={},at={at},source={},cards={cards_text})",
                numbers.group(*group),
                seat_name(*seat),
                zone_name(*zone),
                render_enter_source(source, cards, view, numbers)
            )
        }
        Event::Leave {
            seat,
            to,
            from,
            played,
            cards,
            kinds,
        } => {
            let cards_text = match view {
                ViewMode::Observer(observer) if cards.known_to.contains(observer) => {
                    format!("[{}]", numbers.ids(&cards.truth))
                }
                ViewMode::Observer(_) => format!("<hidden> len={}", cards.truth.len()),
            };
            let to_text = match to {
                LeaveTo::Played => "Played".to_string(),
                LeaveTo::Board(id) => format!("Board({})", numbers.id(*id)),
                LeaveTo::Cemetery => "Cemetery".to_string(),
                LeaveTo::Banished => "Banished".to_string(),
            };
            let played_text = played.as_ref().map_or_else(
                || "played=none".to_string(),
                |play| format!("played={}", render_public_play(play, numbers)),
            );
            let kinds_text = reveal(kinds, view, numbers, |_, kinds| {
                kinds
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            });
            format!(
                "Leave(seat={},to={to_text},from={},played={played_text},cards={cards_text},kinds=[{kinds_text}])",
                seat_name(*seat),
                zone_name(*from)
            )
        }
        Event::Burned {
            seat,
            method,
            card,
            kind,
        } => format!(
            "Burned(seat={},method={},card={},kind={})",
            seat_name(*seat),
            render_draw_method(method, numbers),
            reveal(card, view, numbers, |numbers, id| numbers.id(*id)),
            reveal(kind, view, numbers, |_, kind| kind.to_string())
        ),
        Event::TurnStart { seat } => format!("TurnStart(seat={})", seat_name(*seat)),
        Event::PutFromGroup {
            group,
            filter,
            units,
            all,
        } => format!(
            "PutFromGroup(group={},filter={},units={},all={all})",
            numbers.group(*group),
            render_card_filter(filter, numbers),
            units.len()
        ),
        Event::Gathered { group, cards, from } => format!(
            "Gathered(group={},cards=[{}],from={})",
            numbers.group(*group),
            reveal_ids(cards, view, numbers),
            from.as_ref().map_or_else(
                || "-".to_string(),
                |from| {
                    let names: Vec<String> = from.iter().map(|&g| numbers.group(g)).collect();
                    format!("[{}]", names.join(","))
                }
            )
        ),
        Event::Pick {
            from,
            count,
            by,
            out,
            picked,
            leaves,
            required,
        } => {
            let count_text = reveal(count, view, numbers, |_, count| count.to_string());
            let by_text = match by {
                Picker::Player(seat) => format!("Player({})", seat_name(*seat)),
                Picker::Random(seat) => format!("Random({})", seat_name(*seat)),
                Picker::Effect(seat) => format!("Effect({})", seat_name(*seat)),
            };
            format!(
                "Pick(from={},count={count_text},by={by_text},out={},picked=[{}],leaves={leaves},required={required})",
                render_selector(from, numbers),
                numbers.group(*out),
                reveal_ids(picked, view, numbers)
            )
        }
        Event::Mutate { at, op } => format!(
            "Mutate(at={},op={})",
            render_selector(at, numbers),
            render_reserve_mutation(op, view, numbers)
        ),
        Event::Rekey { from, to } => format!(
            "Rekey(from={},to={})",
            reveal(from, view, numbers, |n, id| n.id(*id)),
            numbers.id(*to)
        ),
        Event::Transform {
            at,
            from,
            into,
            out,
            ids,
        } => format!(
            "Transform(at={},from=[{}],into={},out={},ids=[{}])",
            render_selector(at, numbers),
            reveal_ids(from, view, numbers),
            reveal(into, view, numbers, |_, c| c.to_string()),
            numbers.group(*out),
            reveal_ids(ids, view, numbers)
        ),
        Event::TransformKind {
            seat,
            from,
            into,
            ids,
        } => {
            let pairs = match view {
                ViewMode::Observer(observer) if !ids.known_to.contains(observer) => {
                    "<hidden>".to_string()
                }
                ViewMode::Observer(_) => ids
                    .truth
                    .iter()
                    .map(|&(old, new)| format!("{}->{}", numbers.id(old), numbers.id(new)))
                    .collect::<Vec<_>>()
                    .join(","),
            };
            format!(
                "TransformKind(seat={},from={from},into={into},ids=[{pairs}])",
                seat_name(*seat)
            )
        }
        Event::HandGroupQueued {
            group,
            controller,
            origin,
            snapshot,
            subject,
            public,
        } => format!(
            "HandGroupQueued(group={},controller={},origin={},snapshot=[{}],subject={},public={})",
            numbers.group(*group),
            seat_name(*controller),
            render_hand_origin(origin, *controller, view, numbers),
            reveal(snapshot, view, numbers, |n, cards| {
                cards
                    .iter()
                    .map(|&(id, card)| format!("{}:{card}", n.id(id)))
                    .collect::<Vec<_>>()
                    .join(",")
            }),
            subject.map_or_else(|| "none".to_string(), |id| numbers.id(id)),
            render_hand_public(*public)
        ),
        Event::HandGroupResolved {
            group,
            controller,
            origin,
            public,
        } => format!(
            "HandGroupResolved(group={},controller={},origin={},public={})",
            numbers.group(*group),
            seat_name(*controller),
            render_hand_origin(origin, *controller, view, numbers),
            render_hand_public(*public)
        ),
        Event::Private { owner, event } => format!(
            "Private(owner={},event={})",
            seat_name(*owner),
            render_event(event, view, numbers)
        ),
        Event::HiddenOptions {
            owner,
            group,
            n,
            options,
            active,
        } => format!(
            "HiddenOptions(owner={},group={},n={n},options={},active={})",
            seat_name(*owner),
            numbers.group(*group),
            options.len(),
            active.map_or("none", seat_name)
        ),
        Event::DeckLacks {
            seat,
            filter,
            distinct,
        } => format!(
            "DeckLacks(seat={},filter={},distinct={distinct})",
            seat_name(*seat),
            render_draw_filter(filter, numbers)
        ),
        Event::Random {
            class,
            seat,
            n,
            value,
            drew,
        } => {
            let class_name = match class {
                RandomClass::Public => "Public",
                RandomClass::Constrained => "Constrained",
                RandomClass::Private => "Private",
            };
            format!(
                "Random(class={class_name},seat={},n={},value={},drew={drew})",
                seat_name(*seat),
                reveal(n, view, numbers, |_, n| n.to_string()),
                reveal(value, view, numbers, |n, v| render_random_value(v, view, n))
            )
        }
    }
}

pub fn render_trace_event(event: &Event, observer: Seat, numbers: &mut Numbers) -> Option<String> {
    match event {
        Event::Random { value, .. } if !value.known_to.contains(observer) => None,
        Event::TurnStart { .. } => None,
        Event::Private { owner, event } => {
            if *owner != observer {
                return None;
            }
            Some(format!(
                "Private(owner={},event={})",
                seat_name(*owner),
                render_event(event, ViewMode::Observer(observer), numbers)
            ))
        }
        _ => Some(render_event(event, ViewMode::Observer(observer), numbers)),
    }
}

fn render_view_event(event: &ViewEvent, view: ViewMode, numbers: &mut Numbers) -> String {
    match event {
        ViewEvent::TurnStarted { seat } => format!("TurnStarted(seat={})", seat_name(*seat)),
        ViewEvent::TurnEnded { seat } => format!("TurnEnded(seat={})", seat_name(*seat)),
        ViewEvent::AbilityFired { seat, source, card } => format!(
            "AbilityFired(seat={},source={},card={card})",
            seat_name(*seat),
            source.map_or_else(|| "none".to_string(), |id| numbers.id(id))
        ),
        ViewEvent::Played { seat, card, .. } => {
            format!("Played(seat={},card={card})", seat_name(*seat))
        }
        ViewEvent::Attacked { attacker, target } => {
            let target = match target {
                AttackTarget::Leader => "Leader".to_string(),
                AttackTarget::Unit(id) => format!("Unit({})", numbers.id(*id)),
            };
            format!(
                "Attacked(attacker={},target={target})",
                numbers.id(*attacker)
            )
        }
        ViewEvent::UnitDamaged { unit, amount } => {
            format!("UnitDamaged(unit={},amount={amount})", numbers.id(*unit))
        }
        ViewEvent::LeaderDamaged { seat, amount } => {
            format!("LeaderDamaged(seat={},amount={amount})", seat_name(*seat))
        }
        ViewEvent::LeaderHealed { seat, amount } => {
            format!("LeaderHealed(seat={},amount={amount})", seat_name(*seat))
        }
        ViewEvent::LeaderLifeSet { seat, life } => {
            format!("LeaderLifeSet(seat={},life={life})", seat_name(*seat))
        }
        ViewEvent::LeaderMarksChanged { seat, change } => {
            format!("LeaderMarksChanged(seat={},{change:?})", seat_name(*seat))
        }
        ViewEvent::Destroyed { seat, unit, card } => format!(
            "Destroyed(seat={},unit={},card={card})",
            seat_name(*seat),
            numbers.id(*unit)
        ),
        ViewEvent::Banished { seat, unit, card } => format!(
            "Banished(seat={},unit={},card={card})",
            seat_name(*seat),
            numbers.id(*unit)
        ),
        ViewEvent::ReturnedToHand { seat, unit, card } => format!(
            "ReturnedToHand(seat={},unit={},card={card})",
            seat_name(*seat),
            numbers.id(*unit)
        ),
        ViewEvent::SentToCemetery { seat, unit, card } => format!(
            "SentToCemetery(seat={},unit={},card={card})",
            seat_name(*seat),
            numbers.id(*unit)
        ),
        ViewEvent::Entered { seat, unit, card } => format!(
            "Entered(seat={},unit={},card={card})",
            seat_name(*seat),
            numbers.id(*unit)
        ),
        ViewEvent::Transformed { from, to, card } => format!(
            "Transformed(from={},to={},card={card})",
            numbers.id(*from),
            numbers.id(*to)
        ),
        ViewEvent::Evolved { unit, super_evolve } => {
            format!("Evolved(unit={},super={super_evolve})", numbers.id(*unit))
        }
        ViewEvent::StatsChanged { unit, change } => {
            format!("StatsChanged(unit={},{change:?})", numbers.id(*unit))
        }
        ViewEvent::KeywordsChanged { unit, change } => {
            format!("KeywordsChanged(unit={},{change:?})", numbers.id(*unit))
        }
        ViewEvent::CountdownChanged { unit, countdown } => {
            format!(
                "CountdownChanged(unit={},count={countdown})",
                numbers.id(*unit)
            )
        }
        ViewEvent::TextGranted {
            unit,
            card,
            ability,
        } => format!(
            "TextGranted(unit={},card={card},ability={ability})",
            numbers.id(*unit)
        ),
        ViewEvent::LastWordsLost { unit } => {
            format!("LastWordsLost(unit={})", numbers.id(*unit))
        }
        ViewEvent::DirectAbilityStarted { seat, source, card } => format!(
            "DirectAbilityStarted(seat={},source={},card={card})",
            seat_name(*seat),
            source.map_or_else(|| "-".into(), |id| numbers.id(id))
        ),
        ViewEvent::AbilityEnded { seat, card } => {
            format!("AbilityEnded(seat={},card={card})", seat_name(*seat))
        }
        ViewEvent::SigilsChanged { unit } => {
            format!("SigilsChanged(unit={})", numbers.id(*unit))
        }
        ViewEvent::CrestGained { seat, card } => {
            format!("CrestGained(seat={},card={card})", seat_name(*seat))
        }
        ViewEvent::CrestLost { seat, card } => {
            format!("CrestLost(seat={},card={card})", seat_name(*seat))
        }
        ViewEvent::FaithChanged { seat, faith, value } => format!(
            "FaithChanged(seat={},faith={faith},value={value})",
            seat_name(*seat)
        ),
        ViewEvent::Drawn { seat, card } => format!(
            "Drawn(seat={},card={})",
            seat_name(*seat),
            reveal(card, view, numbers, |_, c| c.to_string())
        ),
        ViewEvent::AddedToHand { seat, card } => format!(
            "AddedToHand(seat={},card={})",
            seat_name(*seat),
            reveal(card, view, numbers, |_, c| c.to_string())
        ),
        ViewEvent::Burned {
            seat,
            card,
            from_deck,
        } => format!(
            "Burned(seat={},card={},from_deck={from_deck})",
            seat_name(*seat),
            reveal(card, view, numbers, |_, c| c.to_string())
        ),
        ViewEvent::DeckOut { seat, bottom } => {
            format!("DeckOut(seat={},bottom={bottom:?})", seat_name(*seat))
        }
        ViewEvent::PutInCemetery { seat, card } => {
            format!("PutInCemetery(seat={},card={card})", seat_name(*seat))
        }
        ViewEvent::CemeteryChanged { seat, amount } => {
            format!("CemeteryChanged(seat={},amount={amount})", seat_name(*seat))
        }
        ViewEvent::Discarded { seat, card } => format!(
            "Discarded(seat={},card={})",
            seat_name(*seat),
            reveal(card, view, numbers, |_, c| c.to_string())
        ),
        ViewEvent::BanishedFromHand { seat, count } => {
            format!("BanishedFromHand(seat={},count={count})", seat_name(*seat))
        }
        ViewEvent::HandReduced { seat, count } => {
            format!("HandReduced(seat={},count={count})", seat_name(*seat))
        }
        ViewEvent::Fused {
            seat,
            card,
            materials,
        } => format!(
            "Fused(seat={},card={card},materials={materials})",
            seat_name(*seat)
        ),
        ViewEvent::FusedTransformed { seat, card } => {
            format!("FusedTransformed(seat={},card={card})", seat_name(*seat))
        }
        ViewEvent::Vanished { seat, card, stats } => {
            format!("Vanished(seat={},card={card},{stats:?})", seat_name(*seat))
        }
        ViewEvent::DeckCountChanged { seat, amount } => {
            format!(
                "DeckCountChanged(seat={},amount={amount})",
                seat_name(*seat)
            )
        }
    }
}

fn render_units(units: &[Unit], numbers: &mut Numbers) -> String {
    units
        .iter()
        .map(|unit| {
            format!(
                "{}:card={}(atk={},life={},evo={},kw={})",
                numbers.id(unit.id),
                unit.card,
                unit.atk,
                unit.life,
                evolution_name(unit.evolution),
                keyword_flags(unit.keywords)
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn render_crests(crests: &[Crest]) -> String {
    crests
        .iter()
        .map(|crest| crest.card.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn render_seat_board(seat: Seat, player: &Player, numbers: &mut Numbers) -> String {
    format!(
        "  seat {}: life={}/{}, pp={}/{}, ep={}, sep={}, hand={}, deck={}, cemetery={}, crests=[{}], board=[{}]",
        seat_name(seat),
        player.life,
        player.max_life,
        player.pp,
        player.max_pp,
        player.ep,
        player.sep,
        player.hand.len(),
        player.deck.len(),
        player.cemetery,
        render_crests(&player.leader_area.crests),
        render_units(&player.board, numbers)
    )
}

fn render_own_hand(player: &Player, db: &CardDb) -> String {
    let hand = player
        .hand
        .iter()
        .map(|card| format!("{}({})", card.card(), card.cost(db.get(card.card()))))
        .collect::<Vec<_>>()
        .join(",");
    format!("    own_hand=[{hand}]\n")
}

pub fn board_block(observer: Seat, game: &Game, db: &CardDb, numbers: &mut Numbers) -> String {
    let view;
    let game = if matches!(game.phase, cardsim_core::Phase::Choosing(seat) if seat != observer) {
        view = game.as_seen_by_opponent_during_choosing();
        &view
    } else {
        game
    };
    let mut out = String::new();
    out.push_str("board:\n");
    for seat in [Seat::First, Seat::Second] {
        let player = &game.players[seat.index()];
        writeln!(out, "{}", render_seat_board(seat, player, numbers)).unwrap();
        if seat == observer {
            out.push_str(&render_own_hand(player, db));
        }
    }
    out
}

pub fn observer_block(
    observer: Seat,
    game: &Game,
    db: &CardDb,
    moments: &[Moment],
    trace_start: usize,
    numbers: &mut Numbers,
) -> String {
    let mut out = String::new();
    writeln!(out, "observer {}", seat_name(observer)).unwrap();
    out.push_str("moments:\n");
    for moment in moments {
        if !moment.known_to.contains(observer) {
            continue;
        }
        writeln!(
            out,
            "  {} stage={:?} known_to={}",
            render_view_event(&moment.event, ViewMode::Observer(observer), numbers),
            moment.stage,
            seats(moment.known_to)
        )
        .unwrap();
    }
    out.push_str(&board_block(observer, game, db, numbers));
    out.push_str("trace:\n");
    if let Some(trace) = game.trace() {
        let trace: &Trace = trace;
        for event in trace.events().skip(trace_start) {
            if let Some(text) = render_trace_event(event, observer, numbers) {
                writeln!(out, "  {text}").unwrap();
            }
        }
    }
    out
}

fn evolution_method_name(method: EvolutionMethod) -> &'static str {
    match method {
        EvolutionMethod::Points => "Points",
        EvolutionMethod::Effect => "Effect",
        EvolutionMethod::Either => "Either",
    }
}
