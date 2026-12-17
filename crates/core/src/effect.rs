//! カードの能力を単なるデータとして表す。カードのスクリプトがこれらの値を組み立て、エンジンが解釈する（`resolve/`）。
//! クロージャではなくデータにしておくと、比べられ、表示でき、数値化の特徴にも使える。

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::card::{CardId, CardKind, Class, Keywords, SigilKind, Tribes};

/// 能力が働く時。ルールは `[rule:…]` の名前で引く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// 【ファンファーレ】：手札からプレイして場に出たとき。
    Fanfare,
    /// プレイしたスペルの効果。
    Spell,
    /// 【ラストワード】：破壊されたとき。
    LastWords,
    /// 【進化時】：EP・SEPを使って進化・超進化したとき（効果による進化では働かない）。
    Evolve,
    /// 【超進化時】：SEPを使って超進化したとき（効果による超進化では働かない）。
    SuperEvolve,
    /// 「これが進化したとき」：効果によるものを含め、どの進化でも。
    AnyEvolution,
    /// 場にある間の「自分のターン終了時」。
    OwnTurnEnd,
    /// 場にある間、持ち主の指定タイプのフォロワーの登場時。能力を持つカード自身が出たときには働かない。`Tribes::NONE` はどのフォロワーでも。
    /// `Target::Entering` が「それ」。
    AllyFollowerEnters(Tribes),
    /// 「これが捨てられたとき」：手札から捨てられたとき。捨てた能力が終わった後に解決する [rule:resolve.queue-order]。
    Discarded,
    /// 【攻撃時】：これが攻撃したとき。
    /// 戦闘より前にすべて解決し、その後に攻撃した側か攻撃されたフォロワーがいない・死んでいれば、戦闘は起きない [rule:combat.triggers-first]。
    /// `Target::Engaged` が攻撃されたフォロワー。
    Strike,
    /// 手札にある間、持ち主のフォロワーが超進化するときに働く（`Target::This` が手札のカード）。
    /// 進化そのものの能力の後 [rule:in-hand.super-evolve]。
    InHandAllySuperEvolved,
    /// 手札にある間、持ち主のフォロワーが進化するとき：そのフォロワーのどの進化でも（EP・SEP・効果。超進化も数える）。
    /// 進化そのものの能力の後に処理待ちに積む [rule:in-hand.evolve]。
    InHandAllyEvolved,
    /// 自分のターン終了時に手札で働く。手札の左から処理待ちに積む [rule:in-hand.turn-end] [rule:resolve.same-trigger-order]。
    InHandOwnTurnEnd,
    /// 自分がカードをプレイしたときに手札で働く。
    /// プレイした時点で手札にあったカードの能力を「プレイしたとき」の段に積む [rule:in-hand.card-played] [rule:play.stage]。
    InHandCardPlayed,
    /// 場のアミュレットの「コストn【アクト】」：1ターンに1回、n PPを払って働く [rule:amulet.act]。
    Engage(u8),
    /// 「これを引いたとき」：ターンのドローか引く効果でデッキから引いたとき（初手とマリガンでは働かない）。`Target::This` が手札のカード。
    /// 処理待ちに積み、引いた能力の後に解決する [rule:resolve.queue-order]。
    Drawn,
    /// このカードが他のカードに与える【ラストワード】のテキスト（`Effect::GrantText`）。
    /// このカード自身では働かず、受け取ったカードが破壊されたときに働く（`Unit::granted`）。
    Granted,
    /// 他のカードに与えるテキストとしての自分のターンの終わり（`Effect::GrantText`）。受け取ったカードのターンの終わりに働く。
    /// 「自分」はこのカードではなく、受け取ったカードの持ち主（超進化したフォロワーは、与えられた「ターンの終わりに自身を破壊する」能力では破壊されない） [rule:text.works-as-holder]。
    /// 与えられたテキストだけが持つ。
    GrantedOwnTurnEnd,
    /// 他のカードに与えるテキストとしての「相手のターン終了時」：テキストを受け取ったカードの相手のターンの終わり（「相手」も `GrantedOwnTurnEnd` の「自分」と同じく受け取ったカードから読む）。
    /// 与えられたテキストだけが持つ。
    GrantedOpponentTurnEnd,
    /// 他のカードに与えるテキストとしての「ターン終了時」（「自分」が無い）：お互いのすべてのターン終了時 [rule:text.works-as-holder]。
    /// 与えられたテキストだけが持つ。
    GrantedTurnEnd,
    /// 「自分のターン開始時」（クレストを付与された順に、次に場のカードを古い順に [rule:turn-start.order]）。
    OwnTurnStart,
    /// 自分の側のリーダーが回復するたび（0回復でも働く） [rule:crest.healed-zero]：クレスト（付与された順）、次に場のカード（古い順）。
    OwnLeaderHealed,
    /// 持ち主のフォロワー（タイプで絞る）が攻撃するとき：攻撃したフォロワーの【攻撃時】と一緒に、戦闘の前に解決する（`Target::Entering` が攻撃したフォロワー）。
    /// 参照するのはクレストの能力だけ。
    AllyFollowerAttacks(Tribes),
    /// 自分が【エンハンス】でプレイしたときに働く。
    /// プレイした時点の信仰・クレスト・場のカードの能力を「プレイしたとき」の段に積む [rule:play.enhance-played] [rule:play.stage]。
    EnhancedPlay,
    /// 持ち主のスペルのプレイ時：スペルをプレイした時点にあった、持ち主のクレスト（付与された順）と場のカード（古い順）。
    /// 「プレイしたとき」の段で処理待ちに積む [rule:play.spell-played] [rule:play.spell-played-order] [rule:play.stage]。
    SpellPlayed,
    /// 場にある間の相手のフォロワーの登場時。`Target::Entering` が「それ」。
    EnemyFollowerEnters,
    /// これの攻撃力か体力が場にいる間に上がったとき：プラスの部分を持つバフ、「ターン終了まで」の攻撃力の上乗せ、場のこのユニットの進化。
    /// 処理待ちに積む [rule:resolve.queue-order]。
    StatRaised,
    /// 「これが場に出たとき」：プレイしたときと効果で出したとき（場が埋まっていたときは働かない）。
    /// 処理待ちに積むので、出したファンファーレの後に解決する [rule:enter.after-fanfare]。
    ThisEnters,
    /// 場にある間の「相手のターン終了時」：ターンプレイヤーのターン終了時の能力の後に、古い順 [rule:turn-end.order] の3。
    OpponentTurnEnd,
    /// 【融合】：能力の1つだけの選択の枠（`ChoiceFilter::FusionMaterial`）が素材を選び、効果は「これに【融合】したとき」（無いカードは `Seq(vec![])`）。
    /// 融合はプレイではない [rule:enter.fanfare-play-only]。`Target::This` がこの手札のカード。
    Fused,
    /// クレストか場のカードの「自分が【融合】したとき」（(card:10173210)）：持ち主が手札のカードに素材を融合したとき。
    /// 一度に何枚融合しても1回の融合につき1回。
    /// 融合したカード自身の「これに【融合】したとき」の後に、融合した時点にあったクレストと場のカードが処理待ちに積む [rule:fusion.ally-fused]。
    AllyFused,
    /// クレストか場のカードが、アミュレットを素材にした融合を見張る（(card:11072110)・(card:11073110)）。
    /// `AllyFused` と同じだが、融合した素材にアミュレットが1枚でもあるときだけ働く [rule:fusion.ally-fused-amulet]。
    /// 1回の融合につき1回。
    AllyFusedAmulet,
    /// 【交戦時】：これがフォロワーを攻撃するか攻撃されるとき、戦闘の前、攻撃した側の【攻撃時】の後。`Target::Engaged` が相手のフォロワー。
    /// 順番が来る前に破壊された防御側は何もしない [rule:combat.clash-order]。
    Clash,
    /// 持ち主のフォロワーのプレイ時：フォロワーをプレイした時点にあった、持ち主のクレスト（付与された順）と場の他のカード（古い順）。
    /// 「プレイしたとき」の段で働く [rule:play.stage]。
    /// `Target::Entering` はプレイしたフォロワー（「それ」）を指す。
    /// そのフォロワーが場を離れても能力は働くが、「それ」を対象とする効果は何もしない [rule:play.follower-played-gone]。
    AllyFollowerPlayed,
    /// 持ち主のアミュレットの【アクト】時：持ち主のクレスト（付与された順）と場のカード（古い順）。アクトそのものの能力の後に処理待ちに積む。
    /// アクトでアミュレットが破壊されても働く [rule:amulet.act-trigger-self-destroy]。
    AllyAmuletEngaged,
    /// 手札にある間の持ち主のアミュレットの【アクト】時：クレストと場のカードより先 [rule:in-hand.act]。
    /// タイプが証拠のアミュレットだけに働かせるときはタイプで絞る（`Tribes::NONE` はどのアミュレットでも）。
    InHandAllyAmuletEngaged(Tribes),
    /// 持ち主がドローしたとき：クレスト（付与された順）と場のカード（古い順）。
    /// デッキから手札に入ったカード（ターンのドローか効果）1枚ごとに1回、「これを引いたとき」の後に処理待ちに積む [rule:draw.ally-drew]。
    /// `Target::Entering` と `Cond::Subject…` が引いた手札のカード。
    AllyDrew,
    /// 持ち主のアミュレットの破壊時：持ち主のクレストと場のカード（消滅したアミュレットでは働かない）。
    /// 破壊されたアミュレットのラストワードと一緒に処理待ちに積む [rule:amulet.destroyed-trigger]。
    AllyAmuletDestroyed,
    /// 名前Xに一致するフォロワーの破壊に反応する。両プレイヤーの場のカードが対象で、破壊対象の持ち主は問わない [rule:transform.named-token-trigger]。
    CardDestroyed(CardId),
    /// 持ち主のフォロワー（タイプで絞る）が別のフォロワーへの攻撃をするとき：`AllyFollowerAttacks` と同じくクレストだけが見張り、フォロワーへの攻撃のときだけ働く。
    AllyFollowerAttacksFollower(Tribes),
    /// 働かない常時の能力：持ち主のクレストが、フォロワーが持つ【ファンファーレ】と【エンハンス】を止める [rule:play.fanfare-enhance-suppressed]。
    NoFollowerFanfare,
    /// 【スペルブースト時】：このカードがスペルブーストしたときに働く。
    /// 手札でもデッキでも働き、処理待ちに積むので、スペルブーストさせた能力の後に解決する [rule:resolve.queue-order]。
    Spellboosted,
    /// 手札にある間の持ち主の【土の秘術】時：自分の場の土の印を実際に消費したときに働く。
    /// 印を消費した能力の後に解決する [rule:in-hand.sigil-spent]。
    /// その時点でカードが手札にもデッキにも無ければ働かない [rule:in-hand.must-be-in-hand]。
    InHandEarthRite,
    /// 手札にある間、名指しのカードが持ち主の場に出たとき（(card:10634120)）：そのカードの登場を数える。
    /// 登場の段に手札の左から処理待ちに積む [rule:in-hand.named-enters] [rule:play.stage]。
    /// `Target::This` が手札のカード。
    InHandAllyCardEnters(CardId),
    /// 持ち主のマナリア・スペルのプレイ時（(card:10833112)）。
    /// `SpellPlayed` と同じで、そのタイプのスペルをプレイしたときだけ（`Tribes::NONE` はどのスペルでも）。
    /// マナリアは公式データのタイプ11（`Tribes::from_id(11)`）。
    SpellPlayedOfTribe(Tribes),
    /// 場にある間の、持ち主のフォロワーが進化するとき（(card:10613110)）：そのフォロワーのどの進化でも（EP・SEP・効果。超進化も進化として数える）。
    /// 進化そのものの能力と「これが進化したとき」の後、手札と信仰の能力の後に処理待ちに積む。
    /// `AllyFollowerEnters` と違い、進化したフォロワー自身にも働く [rule:evolve.ally-evolved-any] [rule:evolve.ally-evolved-order]。
    /// `Target::Entering` が進化したフォロワー。
    AllyFollowerEvolved,
    /// 場にある間、元のコストがn以上の持ち主のフォロワーの登場時（(card:10674110)）。
    /// `AllyFollowerEnters` と同じで、出たフォロワーの元のコストで判定する（コスト変更は参照しない [rule:cond.original-cost-enters]）。
    /// そのカード自身では働かない。
    AllyFollowerEntersOriginalCostAtLeast(u8),
    /// 手札にある間、元のコストがn以上の持ち主のフォロワーの登場時（(card:10673310)）：ほかの手札の能力と一緒に、手札の左から処理待ちに積む [rule:cond.original-cost-enters]。
    /// `Target::This` が手札のカード。
    InHandAllyFollowerEntersOriginalCostAtLeast(u8),
    /// 相手の【…】持ちのフォロワーがリーダーへ攻撃するとき（(card:10474112)）。
    /// そのキーワードを持つ相手のフォロワーがリーダーへ攻撃したとき、守る側のクレストで働く [rule:crest.attacked-by-keyword]。
    /// `Target::Entering` が攻撃したフォロワー。参照するのはクレストの能力だけ。
    EnemyFollowerAttacksLeaderWith(Keywords),
    /// 持ち主のフォロワーが場から離れたとき（(card:10113130)）：そのフォロワーが場からいなくなる。
    /// 破壊・消滅・ほかの領域への移動（変身は場を離れない） [rule:leave.definition] [rule:leave.ally-left-each]。
    /// 手札でも、クレストと場のカードでも働く。
    /// 破壊されたフォロワーのラストワードの後に処理待ちに積む [rule:lastword.destroyed-order]。
    AllyFollowerLeft,
    /// 手札にある間、相手プレイヤーのフォロワーが超進化するとき（(card:10302110)・(card:10303110)）。
    /// そのフォロワーがSEPか効果で超進化したときに働く [rule:in-hand.enemy-super-evolve]。
    /// 進化そのものの能力の後に処理待ちに積む。
    /// `Target::This` が手札のカード。「超進化したとき」は【超進化時】ではないので、効果による進化でも働く。
    InHandEnemySuperEvolved,
    /// 相手のフォロワーの体力を場で下げたとき（(card:10314110)）：そのフォロワーの体力が、効果で場で下げられたとき（手札・デッキでは働かない）。
    /// `Target::Entering` がそのフォロワー。相手のクレストと場のカードが見張る。
    /// 「体力が-された」ときだけ働く（攻撃力だけが下がっても働かない） [rule:stat-down.life-only]。
    EnemyFollowerLifeLowered,
    /// これがダメージを受けて生き残ったとき（(card:10341110)、(card:10344110)、(card:10344120)）。
    /// このユニットがダメージを受け、破壊の判定の後もまだいたとき。
    /// 0ダメージも数え、交戦のダメージも数える。自分のターンに超進化していて受けないダメージも0ダメージとして数える。
    /// これが解決する前に破壊する能力があれば何もしない [rule:damage.survived]。
    /// 「自分のターンごとに1回」はこの型ではなく能力（`Effect::OncePerTurn`）が持つ [rule:crest.once-per-own-turn]。
    SurvivedDamage,
    /// 持ち主のフォロワーが、ダメージの後も場に残ったとき（(card:10344122)）：持ち主のどのフォロワーが残っても働く（0ダメージも数える [rule:damage.survived]）。
    /// `Target::Entering` がそのフォロワー。
    /// クレストと場のカードが見張る（「これが」の形は `SurvivedDamage`）。
    AllyFollowerSurvivedDamage,
    /// 自分の【…】持ちのフォロワーの破壊時（(card:10162110)）：持ち主のそのキーワードを持つフォロワーが壊れたとき（`Keywords::NONE` はどのフォロワーでも）。
    /// クレストと場のカードが見張る。破壊されたフォロワー自身はもういない。
    AllyFollowerDestroyedWithKeyword(Keywords),
    /// 財宝カードのプレイ時か、手札のカードに財宝を【融合】したとき（(card:10323110)、(card:10324122)）。
    /// 財宝のカードを1枚プレイしたか、手札のカードに財宝のカードを融合したとき。
    /// 一度に何枚融合しても1回の行動に1回 [rule:play.loot-or-fused]。その時点にあったクレストと場のカードが見張る。
    LootPlayedOrFused,
    /// コストが変動しているフォロワーのプレイ時（(card:10332210)）：今のコストが元のコストと違うフォロワーを出したとき（元に戻ったコストは数えない [rule:play.loot-or-fused]）。
    /// フォロワーを出した時点にあったクレストと場のカードが見張る。
    AllyFollowerPlayedCostChanged,
    /// 持ち主の別のフォロワーが超進化するとき（(card:10252110)）：その他のフォロワーがSEPか効果で超進化したとき（`InHandEnemySuperEvolved` と同じく「超進化したとき」）。
    /// 進化そのものの能力と「これが進化したとき」の後に処理待ちに積む。
    /// `AllyFollowerEvolved` と違い、超進化したフォロワー自身では働かない [rule:evolve.ally-other-super-evolved]。
    /// `Target::Entering` が超進化したフォロワー。
    OtherAllyFollowerSuperEvolved,
    /// デッキで働く「自分のターン開始時」（(card:10404110)）。
    /// クレストと場のカードの「自分のターン開始時」の能力の後に出す [rule:turn-start.order] [rule:turn-start.direct-summon]。
    /// カウントダウンで失ったクレストの【ラストワード】と割れたアミュレットの【ラストワード】はその後。
    /// 効果は `Effect::If(条件, Effect::DirectSummon)` の形。条件はデッキのカードの個体ではなく持ち主で読む。
    DeckOwnTurnStart,
    /// デッキで働く「自分のターン終了時」（(card:10904110)）：自分のターン終了時の場の能力の後に解決する（《カードQ&A:10903210》）。
    /// 効果の形は `DeckOwnTurnStart` と同じ。
    DeckOwnTurnEnd,
    /// 【直接召喚】で場に出た直後に働く能力（(card:10404110)）。
    /// ターン開始時に先に積まれるクレストの【ラストワード】・場のカードの開始時の能力・割れたアミュレットの【ラストワード】の後に解決する [rule:turn-start.direct-summon]。
    DirectSummoned,
    /// 働かない常時の能力。【信仰】が持つと、【モード】の選択数が1増える（(card:10354110)）。
    /// 与えるたびに重なる（《カードQ&A:10354110》）。
    ModeCountPlusOne,
    /// 持ち主のカードのプレイ時に、場にそれと同じ元のコストの別のカードがあった（(card:10503210)）：その時点にあったクレストと場のカード。
    /// プレイしたカードの能力が働く前の場を参照し、この能力を持つカード自身も数える [rule:play.other-same-cost-on-board]。
    /// 「プレイしたとき」の段に積む [rule:play.stage]。
    AllyCardPlayedSameCostOnBoard,
    /// このクレストを持ったとき（(card:10304112)）。
    CrestGained,
    /// 場にある間の「これが場で消滅したとき」：消滅で場から取り除かれたとき。
    /// 破壊では働かず、印の合算で消滅したときにも働く [rule:leave.banished-trigger]。
    /// 処理待ちに積むので、消滅を起こした能力の後に解決する [rule:resolve.queue-order]。
    BanishedFromField,
    /// 場にある間の、場の自分のカードが消滅したときの誘発：持ち主のフォロワーかアミュレットが場で消滅したとき。
    /// 対象は(card:11052110)・(card:11053110)・(card:11054110)。
    /// 証拠の合算で消えたアミュレットも数え [rule:leave.banished-watchers]、消えたカード1枚につき1回、場の古い順に処理待ちに積む。
    /// 見張るカード自身が消滅したときには、もう場にいないので働かない。
    /// `Target::This` は見張るカードのままで、消えたカードのカードIDと進化は `Ctx::gone` の小さな姿が持つ。
    /// この能力が `Cond::ThisEvolved`・`Cond::ThisSuperEvolved`・`Effect::SummonDeadCard` を使うと、見張るカードではなく消えたカードの姿を読む。
    AllyCardBanishedFromField,
    /// 場にある間の、相手のフォロワーが場から消滅したときの誘発（(card:11064120)）：相手のフォロワーが場から消滅したとき [rule:leave.banished-watchers]。
    /// 消えたフォロワーはもう場にいないので、そのカードと進化は `Ctx::gone` の小さな姿が持ち、コピーのための全体の姿は `Effect::CopyBanishedToBoard` が読む。
    /// この能力が `Cond::ThisEvolved`・`Cond::ThisSuperEvolved`・`Effect::SummonDeadCard` を使うと、見張るカードではなく消えたフォロワーの姿を読む。
    EnemyFollowerBanishedFromField,
}

impl Trigger {
    /// 他のカードに与えるテキストのトリガー（`Effect::GrantText`）。
    /// このトリガーの能力はカード自身からは働かず、与えられたカードの能力としてだけ働く。
    pub const fn is_granted_text(self) -> bool {
        matches!(
            self,
            Trigger::Granted
                | Trigger::GrantedOwnTurnEnd
                | Trigger::GrantedOpponentTurnEnd
                | Trigger::GrantedTurnEnd
        )
    }

    /// 「手札で働く」：カードが手札にある間だけ働く（`Target::This` が手札のカード）。
    pub fn works_in_hand(self) -> bool {
        matches!(
            self,
            Trigger::InHandAllySuperEvolved
                | Trigger::InHandAllyEvolved
                | Trigger::InHandOwnTurnEnd
                | Trigger::InHandCardPlayed
                | Trigger::InHandAllyAmuletEngaged(_)
                | Trigger::InHandEarthRite
                | Trigger::InHandAllyCardEnters(_)
                | Trigger::InHandAllyFollowerEntersOriginalCostAtLeast(_)
                | Trigger::InHandEnemySuperEvolved
        )
    }
}

/// 能力が解決するとき（か選ぶとき）に計算する数。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Const(i32),
    /// Xは、選んだカードのコストを合計した値：解決中の能力がここまでに捨てたカードのコストの合計（無ければ0）。
    DiscardedCost,
    /// 「Xはこれのコスト」：解決中のカードを、プレイしたか捨てたときのコスト。
    ThisCost,
    /// Xは、自分の場のフォロワーを数えた値：持ち主の場の生きているフォロワー。
    AllyFollowerCount,
    /// Xは、両方の場のフォロワーを数えた値：両方の場の生きているフォロワー。
    AllFollowerCount,
    /// Xは、ここまでに引いたカードのコストを合計した値：解決中の能力の前の段が引いた・加えたカードの今のコストの合計（無ければ0）。
    /// 「それ」のまとまり（`Target::Added`）ではなく、能力全体の合計 [rule:referent.same-sentence]。
    AddedCost,
    /// 「Xはこれで回復した値」：解決中の能力の前の回復の段が実際に回復した体力（体力が減っていなければ0）。
    LastHealed,
    /// Xは自分の【コンボ】の値：計算する時点の持ち主の `Player::combo`。
    Combo,
    /// 「Xはこれの攻撃力である」：元のユニットの今の攻撃力（場にいなければ0）。
    ThisAtk,
    /// 「Yはこれの体力である」：元のユニットの今の体力（場にいなければ0）。
    ThisLife,
    /// Xは、自分の場の別のフォロワーを数えた値（元のカードは除く）。
    OtherAllyFollowerCount,
    /// Xは、このバトルで自分の場に出たアーティファクトフォロワーの種類数。
    ArtifactKinds,
    /// 今解決している融合で、これに融合したカードのコストを合計した値（手札でのコスト）。
    FusedCost,
    /// Xは、これに融合したカードの名前の種類数：ここまでにこのカードに融合した名前の種類。
    FusedKinds,
    /// Xは、自分の場の【守護】持ちのフォロワーの数。
    AllyWardFollowerCount,
    /// Xは、自分の手札にあるアミュレットの数。
    HandAmuletCount,
    /// Xは、これでデッキに戻したカードの数：解決中の能力の最後の `Effect::HandAllToDeck` がデッキに戻したカード。
    ReturnedCount,
    /// 「Xはこれのスペルブーストした回数 + n」：Xがスペルブーストの回数を数えるカードのX（例：(card:10131320) はn = 2）。
    /// プレイした時点で読む [rule:spellboost.x-from-count]。
    SpellboostsFrom(i32),
    /// Xは、自分の場のその種類の印の数（土の印・証拠）。
    AllySigils(SigilKind),
    /// このバトルで自分の場に出た、同名の別のカードの数（(card:10931110)）。
    /// 場に出たものだけを数え（場の上限で出られなかったもの・変身は数えない）、解決中のこれ自身は除く [rule:count.same-name-entered]（《カードQ&A:10931110》）。
    EnteredThisBattleNamed(CardId),
    /// 合計が信仰値になるようランダムに分けたX/Y/Zのn番目（0 = X、1 = Y、2 = Z）。
    /// `Effect::SplitFaith` が決めた値を読む [rule:faith.random-split]。
    FaithSplit(u8),
    /// Xは、場のフォロワーの数から自分の場のフォロワーの数を引いた値（(card:10811110)）。
    /// 相手の場のフォロワーの数 − 自分の場のフォロワーの数（負になることもある。0以下なら何もしない側で止める）。
    EnemyMinusAllyFollowerCount,
    /// 「Xは選んだカードの攻撃力である」（(card:10473110)）：選んだカードの今の攻撃力。
    /// 手札では `atk_mod` 込みの値（コスト変更と同じく手札での変更を反映する） [rule:damage.x-chosen-attack]、場ではそのままの値。
    ChosenAttack(usize),
    /// Xは、自分の場の元のコストがn以上のフォロワーの数（(card:10674110) の【超進化時】）。
    /// コスト変更は無視する [rule:cond.original-cost]。
    AllyFollowersOfOriginalCostAtLeast(u8),
    /// `-v`（「-0/-X」のXをそのまま体力の減少に使う。(card:10714110)）。
    Neg(Box<Value>),
    /// （条件が成り立つときの値、成り立たないときの値）
    If(Box<Cond>, Box<Value>, Box<Value>),
    /// Xは、自分の手札のカードの数（(card:10111130)、(card:10113120)）：持ち主の手札のうちフィルターに適合するカードの枚数。
    /// プレイしているカードはもう手札に無く、同じ能力の前の段で引いたカードは数える（《カードQ&A:10111130》：手札が埋まっていれば9）。
    /// 手札のコストは今のコストで判定する（`CardFilter::matches_at`）。
    HandCount(CardFilter),
    /// Xは、自分の場の指定タイプのフォロワーの数（(card:10132120)）。
    AllyFollowerCountOfTribe(Tribes),
    /// Xは、自分の場の他のカードの数（(card:10371110)、(card:10373110)、(card:10374110)）。
    /// 解決中のカードを除いた、持ち主の場のフォロワーとアミュレット。
    OtherAllyCardCount,
    /// Xは、自分のクレストの数（(card:10362210)、(card:10363210)、(card:10364112) ほか）：持ち主が持つクレスト。
    /// 解決中のクレストも数え、信仰は数えない [rule:crest.count-includes-self] [rule:crest.count-excludes-faith]。
    CrestCount,
    /// Xは、これで破壊したカードの数（(card:10163110)）。
    /// 解決中の能力の破壊の段がここまでに場から取り除いたカード（ダメージの段で死んだものは数えない [rule:count.destroyed-by-ability]）。
    DestroyedCount,
    /// 「Xは選んだカードの体力である」（(card:10262310)）：選択の枠nで選んだカードの今の体力。
    /// 手札では `life_mod` 込み、場ではそのまま（体力の `ChosenAttack`）。
    ChosenLife(usize),
    /// このターンに破壊された、そのタイプの自分のフォロワーの印刷された攻撃力の合計（(card:90034120)）。
    /// そのようなフォロワーをすべて数える。破壊されたフォロワーは印刷の値で数え、これ自身も含む 《FAQ:s99nerwk4》。
    DestroyedTribeAtkThisTurn(Tribes),
    /// `DestroyedTribeAtkThisTurn` の、印刷された体力版（(card:90034120) のY）。
    DestroyedTribeLifeThisTurn(Tribes),
    /// デッキから取り除いた枚数のX（(card:10543110)）：解決中の能力の `Effect::BanishDeck` が消滅させた枚数。
    DeckBanishedCount,
    /// Xは、これで捨てた枚数（(card:11044110)）：解決中の能力の捨てる段がここまでに捨てたカード。
    DiscardedCount,
    /// 相手リーダーの最大体力から現在体力を引いた差をXにする（(card:11044120)）。
    EnemyLeaderMissingLife,
}

impl Value {
    pub fn when(cond: Cond, then: i32, otherwise: i32) -> Self {
        Value::If(
            Box::new(cond),
            Box::new(Value::Const(then)),
            Box::new(Value::Const(otherwise)),
        )
    }
}

impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Const(v)
    }
}

/// 能力が働く条件。`Effect::If`・`Effect::IfElse`・`Value::If` が読む。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Cond {
    /// 【エンハンス_n】を適用してプレイした。
    Enhanced(u8),
    /// 【覚醒】：持ち主のPPの最大値が7以上。
    Overflow,
    /// 働かせた進化が超進化。
    SuperEvolving,
    MaxPpAtLeast(u8),
    OwnLeaderLifeAtMost(i32),
    /// 「超進化可能ターン」：持ち主の自分のターン数が超進化を許す（SEPが残っているかは問わない [rule:evolve.super-turn]）。
    SuperEvolveTurn,
    /// 自分の手札のスペルの数がn以上（解決中のカード自身は手札に無い）。
    HandSpellsAtLeast(u8),
    /// 自分の場のカードの数がn以上（フォロワーとアミュレット）。
    OwnBoardAtLeast(u8),
    /// 自分の場に超進化済みのフォロワーがいるとき。
    OwnSuperEvolvedFollower,
    /// 自分の場に進化済みのフォロワーがいるとき（超進化したものも数える）。
    OwnEvolvedFollower,
    /// 「これが進化後なら」（超進化も進化として数える）。
    /// 【ラストワード】では、盤面ではなく破壊された時点のカードと進化を読む（`Ctx::gone` の小さな姿） [rule:grant.lastword-evolved-state]。
    ThisEvolved,
    /// 捨てることについての「〜を選んだなら」：解決中の能力がこの種類のカードを捨てた。
    DiscardedKind(CardKind),
    /// 「これのコストがnなら」（プレイしたか捨てたときのコスト。`Value::ThisCost` を参照）。
    ThisCostIs(u8),
    /// 「フォロワーへの攻撃なら」（【攻撃時】の能力の中で）。
    AttackingFollower,
    /// 攻撃先のフォロワーの体力が減っている：交戦相手の現在体力が最大値より低い。
    EngagedDamaged,
    /// 「元のコストnのフォロワーが〜したとき」：能力を働かせたユニット（`Target::Entering` か超進化したフォロワー）の元のコストがn。
    SubjectOriginalCostIs(u8),
    /// 自分の手札の元のコストが大きい順にn枚の合計が、相手の手札の元のコストが大きい順にn枚の合計より大きい（n枚未満ならある分すべて） [rule:cost.top-three-sum]。
    HandTopOriginalCostsExceed(u8),
    /// 前の自分のターンに、自分のフォロワーが相手リーダーへ攻撃していたとき：持ち主の前のターンに、相手プレイヤーのリーダーへの攻撃を宣言した [rule:combat.attacked-last-turn]。
    AttackedLeaderLastTurn,
    /// 【連携_n】：持ち主の `followers_entered >= n`。
    RallyAtLeast(u8),
    /// 「自分のターンなら」：手番の席が持ち主。
    OwnTurn,
    /// 【奥義】／【解放奥義】のゲージがn以上。
    /// ゲージはプレイ時の持ち主の `turns_taken` と、そのカードの `evolutions_seen` の合計。
    GaugeAtLeast(u8),
    /// 【コンボ_n】：持ち主の `Player::combo >= n`。計算する時点で読む。
    /// そのためターン終了時の判定は、そのターンの最後の数を読む [rule:combo.turn-end]。
    ComboAtLeast(u8),
    /// このバトルで自分の場に出たアーティファクトフォロワーの種類がn以上なら。
    ArtifactKindsAtLeast(u8),
    /// 自分の場に元のコストがn以上のフォロワーがいるとき。コスト変更は無視する [rule:cond.original-cost]。
    OwnFollowerOriginalCostAtLeast(u8),
    /// `Value::FusedCost >= n`。
    FusedCostAtLeast(u8),
    /// `Value::FusedKinds >= n`（これに融合していたなら1）。
    FusedKindsAtLeast(u8),
    /// 自分のデッキに同名のカードが無いなら：今のデッキに同じ名前のカードが2枚無い（1枚なら成り立つ、0枚でも成り立つ） [rule:cond.highlander-one] [rule:cond.highlander-zero]。
    DeckHighlander,
    /// 自分の場にあるアミュレットの数がn以上なら。
    OwnAmuletsAtLeast(u8),
    /// 「自分の場に元のコストn以上のカードがあるなら」（フォロワーとアミュレット）。
    OwnCardOriginalCostAtLeast(u8),
    /// 「自分の場の（他の）元のコストnのカードの枚数がm以上なら」：フォロワーとアミュレットを数える（証拠も数える） [rule:cond.original-cost-count]。
    /// `other` はこれ自身を除く。
    /// コスト変更は参照しない [rule:cond.original-cost]。
    OwnCardsOfOriginalCostAtLeast {
        cost: u8,
        count: u8,
        other: bool,
    },
    /// 「選んだなら」：選択の枠が何かを選んだ。
    Chose(usize),
    /// 選択の枠nが、選んだときに持ち主の場にあったその種類のカードを選んだ。
    /// 選んだカードが後の段で場を離れても答えは変わらない。
    ChoseAlly(usize, CardKind),
    /// コストが1・3・5のカードを引いたとき：対象の手札のカードの今のコストがビットの集合に入る（ビットnがコストn）。
    SubjectCostIn(u16),
    /// 対象のユニット（`Target::Entering`）が超進化している。
    SubjectSuperEvolved,
    /// 「自分のカードXが場に出たとき」。対象がカードXと同じ名前。
    SubjectNamed(CardId),
    /// 「自分の（クラス）・フォロワーが…」：対象のクラス。
    SubjectClass(Class),
    /// 自分の手札に同じコストのカードがn枚以上あるなら（今のコスト） [rule:cond.hand-same-cost]。
    HandSameCostAtLeast(u8),
    /// 自分のリーダーの体力が、相手プレイヤーのリーダーの残り体力より大きいとき（同点は満たさない [rule:cond.leader-life-greater]）。
    OwnLifeAboveEnemy,
    /// 自分の場に、ラストワードを持ったカードがあるとき（印刷されていて失っていないもの、または付与されたもの）。
    OwnLastWordsCard,
    /// Xがスペルブーストの回数を数えるカードの「Xがn以上なら」（例：(card:10834110)）。
    SpellboostsAtLeast(u8),
    /// このバトルで自分の場に出た、同名の別のカードがn枚以上なら（(card:10931110) [rule:count.same-name-entered]）。
    /// `Value::EnteredThisBattleNamed` と同じ数え方。
    EnteredThisBattleNamedAtLeast(CardId, u8),
    /// 「自分の場にカードXがあるなら」（(card:90023110)、(card:90014320)、(card:10364112)）。
    /// カードXと同じ名前の場の生きているユニット。
    /// フォロワーもアミュレットも。
    OwnNamedOnBoard(CardId),
    /// 自分と相手プレイヤーのPP最大値がnのとき（(card:10304120)）：両方のプレイヤーのPPの最大値がn以上。
    /// 最大値は10で止まるので、「10なら」は「10以上」と同じ条件。
    BothMaxPpAtLeast(u8),
    /// このターン、自分のフォロワーがまだ攻撃していないとき：持ち主のフォロワーがこのターンに攻撃を宣言していない。
    /// 攻撃してから場を離れたフォロワーも数える [rule:combat.rest]。
    NoAllyFollowerAttackedThisTurn,
    /// 「これの体力がn以下なら」（(card:10343110)）：解決中の場のカードの今の体力（場にいなければ成り立たない）。
    ThisLifeAtMost(i32),
    /// これの攻撃力が体力を下回るなら：解決中の場のカードの今の攻撃力が今の体力より小さい。
    /// 等しいときは成り立たない。
    ThisAtkLessThanLife,
    /// これの攻撃力が体力を上回るなら：解決中の場のカードの今の攻撃力が今の体力より大きい。
    /// 等しいときは成り立たない。
    ThisAtkGreaterThanLife,
    /// このターンに自分がアクトした（タイプの）アミュレットがあるなら：持ち主がこのターンに【アクト】したアミュレットのうち、タイプに適合するものがある（`Tribes::NONE` はどのアミュレットでも）。
    /// アクトしたアミュレットがもう場に無くても成り立つ [rule:amulet.act-this-turn]。
    ActedAmuletThisTurn(Tribes),
    /// 「出た・選ばれたフォロワーが【…】を持つ」（(card:10264122)）：対象のユニット（`Target::Entering`）がそのキーワードを持つ（付与されたものも）。
    SubjectHasKeyword(Keywords),
    /// 「自分の手札の枚数がn以上なら」（(card:10174112)）：手札のすべてのカード（解決中のカード自身は手札に無い）。
    HandCountAtLeast(u8),
    /// 「これが超進化後なら」（(card:10153110)）：解決中のユニットの進化が超進化（ふつうの進化は数えない。`Cond::ThisEvolved` はどちらでも成り立つ）。
    /// 【ラストワード】では、`ThisEvolved` と同じく破壊された時点のユニットを読む [rule:cond.barrier-under-super]。
    ThisSuperEvolved,
    /// 持ち主のフォロワーのバトル通算の進化回数がn以上（`Player::battle_evolves`）。
    /// 効果による進化も超進化も数える [rule:ougi.battle-evolve-count]。
    BattleEvolvesAtLeast(u16),
    /// 持ち主がバトル中に出したカードの印刷コストの集合が、ビットの集合のすべてを含む（(card:10903210)、(card:10904110)）。
    /// ビットnがコストn。
    PlayedOriginalCostsInclude(u16),
    /// 場に、これ以外の元のコストnのカードがある（(card:10501110)）：両方の場のフォロワーとアミュレット。
    OtherCardOfOriginalCostOnBoard(u8),
    /// `DeckHighlander` を、カードをプレイした時点で判定する。同じカードの能力や前の段が引いても答えは変わらない [rule:cond.highlander-at-play]。
    /// 置いてよいのは【ファンファーレ】とスペルの能力の、`If`・`IfElse`・`Value::If` の条件で、`Afterwards` の中には置かない（`crates/cards` のテストが見張る）。
    /// 選択の枚数の中の条件は、選ぶ段階でその場で読む。同じプレイの中なので答えは変わらない。
    DeckHighlanderAtPlay,
    Not(Box<Cond>),
}

/// `Effect::DamageRandom` が選ぶ範囲。どれも等しい確率で、回ごとに場を見て引き直す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RandomDamagePool {
    /// 相手の場のフォロワーと相手のリーダー。
    EnemyFollowersAndLeader,
    /// 場の他のフォロワーとリーダーすべて。
    OtherFollowersAndLeaders,
}

/// `Effect::BanishDeck` が消滅させるデッキのカード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeckBanish {
    /// 今のコストがビットの集合に入るカード（(card:10543110)）。ビットnがコストn。
    Costs(u16),
    /// 元のコストがn以下のカード（(card:11044110)）。
    /// コスト変更は参照しない [rule:cond.original-cost] [rule:cond.original-cost-deck]。
    OriginalCostAtMost(u8),
    /// 特定のカード（(card:10974110) の古い版）。
    Card(CardId),
}

/// 条件付きのドロー（「自分のデッキから〜を引く」）が取ってよいデッキのカード。
/// `None` の欄は any。
/// [`CardFilter::ANY`] から始めてカードの文面にあることだけを書く（`CardFilter { kind: Some(CardKind::Follower), ..CardFilter::ANY }`）。
/// こうすれば欄を足しても `crates/cards` を直さずに済む。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CardFilter {
    pub kind: Option<CardKind>,
    pub class: Option<Class>,
    /// 「（タイプ）・カード」：カードが持つべきタイプ（`Tribes::NONE` は any）。
    pub tribe: Tribes,
    pub min_cost: Option<u8>,
    pub max_cost: Option<u8>,
    /// 「コストXのカード」：コストがちょうどX。Xは解決中の能力の `Value` から読む（(card:10111140)：X =【コンボ】）。
    /// [`CardFilter::matches_at`] はこれを読めないので、`Game::filter_matches` が計算する。
    /// `Value::HandCount` が `CardFilter` を持つので `Box` にしている。
    pub cost: Option<Box<Value>>,
    /// 特定のカード（「自分のデッキから…を引く」）。
    pub card: Option<CardId>,
    /// 「【…】を持つ」：カードが持つべき常時のキーワード（`Keywords::NONE` は any）。
    pub keywords: Keywords,
    /// 「体力nのフォロワー」：カードの定義の体力で見る（デッキを見る(card:10363112)）。
    /// 場のフォロワーは `Target::EnemyFollowersWithLife` が今の体力で見る [rule:cond.life-current]。
    pub life: Option<u8>,
    /// 「【融合】を持つ」：能力の選択の枠に `ChoiceFilter::FusionMaterial` を持つカード（(card:11072110)）。
    pub fusion: bool,
    /// 「元のコストn以上の」：印刷されたコスト。コスト変更は参照しない [rule:cond.original-cost]。
    pub min_original_cost: Option<u8>,
}

impl CardFilter {
    /// すべての欄が既定の値で、どのカードにも適合する。
    pub const ANY: CardFilter = CardFilter {
        kind: None,
        class: None,
        tribe: Tribes::NONE,
        min_cost: None,
        max_cost: None,
        cost: None,
        card: None,
        keywords: Keywords::NONE,
        life: None,
        fusion: false,
        min_original_cost: None,
    };
}

/// 能力を働かせるときにプレイヤーが選ぶもの（「〜を選ぶ」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChoiceFilter {
    /// 相手の場のフォロワー（オーラ・潜伏を除く）。
    EnemyFollower,
    /// 相手の場のフォロワー、または相手プレイヤーのリーダー（フォロワーの候補はオーラ・潜伏を除く）。
    EnemyFollowerOrLeader,
    /// 自分の場の別のフォロワー。
    OtherAllyFollower,
    /// 自分の手札のフォロワー。
    AllyHandFollower,
    /// 自分の手札（どのカードでも）。スペル自身のカードは候補にならない。
    AllyHandCard,
    /// 自分の手札のスペル。
    AllyHandSpell,
    /// 自分の手札にある【スペルブースト時】持ちのカード（`CardDef::has_spellboost`。スクリプトから）。
    AllyHandSpellboost,
    /// 自分の場のフォロワー（どのフィルターとも同じく、能力を持つカード自身は除く）。
    AllyFollower,
    /// 自分の場のカード（フォロワーとアミュレット）。
    AllyCard,
    /// 場のカード：両方の側のフォロワーとアミュレット（相手のオーラ・潜伏は除く）。
    BoardCard,
    /// 相手の場の体力n以下のフォロワー（オーラ・潜伏を除く）。
    EnemyFollowerLifeAtMost(u8),
    /// 相手の場の体力の減っているフォロワー（オーラ・潜伏を除く）。
    EnemyDamagedFollower,
    /// 自分の場の別の、進化前のフォロワー。
    OtherAllyUnevolvedFollower,
    /// 「自分の場のカードX 1枚」（(card:10632310)・(card:10932110)・(card:10933110)）。
    /// 名前で絞る。
    AllyFollowerNamed(CardId),
    /// 「自分の場の指定タイプのフォロワー1枚」（(card:10032110) のゴーレム）。
    /// `Tribes::NONE` はどのフォロワーでも。
    AllyFollowerOfTribe(Tribes),
    /// 「自分の手札の指定タイプのフォロワー1枚」（(card:10473110)、(card:10572110)）。
    /// `max_cost` は「コストn以下」（手札での今のコストで判定する。コストが上がったカードは選べない 《FAQ:c3tyt-ib2f》）。
    AllyHandFollowerOfTribe { tribe: Tribes, max_cost: Option<u8> },
    /// 「自分の場の元のコストn以上のフォロワー1枚」（(card:90074320)）：コスト変更は無視する [rule:cond.original-cost]。
    AllyFollowerOfOriginalCostAtLeast(u8),
    /// 「場の他のフォロワー1枚」（(card:10534120)）：両方の盤面から選べて、能力を持つカード自身（「他の」）は除く。
    /// このターンに攻撃したフォロワーも選べる。相手の盤面ではオーラ・潜伏を除く（`chosen_by_enemy`）。
    OtherFollower,
    /// 【融合】の素材。フィルターに適合する手札の他のカードを何枚でも（1枚以上。`Pick::Done` で選び終える）。
    FusionMaterial(FusionFilter),
    /// 【モード】：能力のn個の選択肢（`Effect::Modes`）から選ぶ。選ぶ数が選択肢の数に届くときは、聞かずにすべてを取る。
    Mode(u8),
    /// 自分の手札にあるアミュレット1枚（(card:10161110)）：手札のアミュレットだけ。
    AllyHandAmulet,
    /// 「相手の場のカード1枚」（(card:10204110)）。
    /// フォロワーとアミュレット（相手のカードを選ぶときはいつもどおり、オーラ・潜伏と印を持つアミュレットを除く [rule:earth-sigil.untargetable] [rule:evidence.untargetable]）。
    EnemyBoardCard,
    /// 「場のフォロワー1枚」（(card:10201310)）：両方の側のフォロワー。アミュレットは選ばない（`BoardCard` との違い）。
    /// 相手の側はオーラ・潜伏を除く。
    BoardFollower,
    /// 相手の場の超進化済みのフォロワー1枚（(card:10261110)）。効果による超進化でも超進化済み（出来事ではなく状態で判定する）。
    EnemySuperEvolvedFollower,
    /// 「相手の場の攻撃力n以下のフォロワー1枚」（(card:10272120)）：今の攻撃力（バフとダメージを含む）。
    EnemyFollowerAtkAtMost(u8),
    /// 「自分の場の【…】を持つフォロワー1枚」（(card:10262310)）：付与されたキーワードも数える。
    AllyFollowerWithKeyword(Keywords),
}

impl ChoiceFilter {
    /// 手札かデッキのカードを選ぶ枠か（[`crate::trace::Selector::Choice`] で書けるか）。
    pub const fn picks_reserve(&self) -> bool {
        matches!(
            self,
            ChoiceFilter::AllyHandFollower
                | ChoiceFilter::AllyHandCard
                | ChoiceFilter::AllyHandSpell
                | ChoiceFilter::AllyHandSpellboost
                | ChoiceFilter::AllyHandAmulet
                | ChoiceFilter::AllyHandFollowerOfTribe { .. }
                | ChoiceFilter::FusionMaterial(_)
        )
    }
    /// 手札かデッキのカードがこのフィルターの候補になるか。
    /// [crate::trace::Selector::Choice] の判定は `Game::candidates` の手札とデッキの分と同じ規則で、選んだカード・能力の発生源を除くかは呼び出し側が決める。
    pub fn matches_reserve_card(
        &self,
        db: &crate::card::CardDb,
        card: &crate::state::ReserveCard,
    ) -> bool {
        let def = db.get(card.card);
        match *self {
            ChoiceFilter::AllyHandFollower => def.kind == CardKind::Follower,
            ChoiceFilter::AllyHandCard => true,
            ChoiceFilter::AllyHandSpell => def.kind == CardKind::Spell,
            ChoiceFilter::AllyHandAmulet => def.kind == CardKind::Amulet,
            ChoiceFilter::AllyHandSpellboost => def.has_spellboost,
            ChoiceFilter::AllyHandFollowerOfTribe { tribe, max_cost } => {
                def.kind == CardKind::Follower
                    && def.tribes.matches(tribe)
                    && max_cost.is_none_or(|m| card.cost(def) <= m)
            }
            ChoiceFilter::FusionMaterial(filter) => filter.matches(db, def),
            // 手札もデッキも選ばない枠。新しい枠を足したらここでコンパイルが止まる。
            ChoiceFilter::EnemyFollower
            | ChoiceFilter::EnemyFollowerOrLeader
            | ChoiceFilter::OtherAllyFollower
            | ChoiceFilter::AllyFollower
            | ChoiceFilter::AllyCard
            | ChoiceFilter::BoardCard
            | ChoiceFilter::EnemyFollowerLifeAtMost(_)
            | ChoiceFilter::EnemyDamagedFollower
            | ChoiceFilter::OtherAllyUnevolvedFollower
            | ChoiceFilter::AllyFollowerNamed(_)
            | ChoiceFilter::AllyFollowerOfTribe(_)
            | ChoiceFilter::AllyFollowerOfOriginalCostAtLeast(_)
            | ChoiceFilter::OtherFollower
            | ChoiceFilter::Mode(_)
            | ChoiceFilter::EnemyBoardCard
            | ChoiceFilter::BoardFollower
            | ChoiceFilter::EnemySuperEvolvedFollower
            | ChoiceFilter::EnemyFollowerAtkAtMost(_)
            | ChoiceFilter::AllyFollowerWithKeyword(_) => false,
        }
    }
}

/// カードの【信仰】（信仰値の初期値と、増える条件）。印刷された性質なのでカードのスクリプトに書く。
/// カードと一緒に見せる文面は公式サイトのデータ（`specific_effect_card_info` の type 4）から来る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaithDef {
    pub start: u32,
    pub gain: FaithGain,
}

/// 【信仰】の値を1上げるもの [rule:faith.increase]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaithGain {
    /// 【モード】を選ぶカードをプレイしたとき（いくつ選んでも+1）。
    ModePlay,
    /// 持ち主のフォロワーが進化するとき。
    AllyEvolved,
    /// 【エンハンス】でカードをプレイしたとき。
    EnhancedPlay,
    /// 名指しのカードが自分の場に出たとき。
    CardEntered(CardId),
    /// 持ち主のアミュレットの破壊時。
    AmuletDestroyed,
}

/// カードに融合してよい手札のカード（「【融合】…」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FusionFilter {
    /// 「（クラス・）（タイプ・）カード／アミュレット」：`None`・`Tribes::NONE` は any。
    Kind {
        kind: Option<CardKind>,
        class: Option<Class>,
        tribe: Tribes,
    },
    /// 「カードAやカードB」。
    Names(CardId, CardId),
}

/// 【モード】の能力が持てる選択肢の数の最大（行動の空間の大きさ）。
pub const MAX_MODES: usize = 4;

/// 能力の選択の枠1つの仕様。何をいくつ選ぶか。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChoiceSpec {
    pub filter: ChoiceFilter,
    /// 選ぶ数。能力を働かせるときに計算する。
    pub count: Value,
}

/// `Target::RandomAllyWhere` がどの自分のフォロワーから選ぶか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AllyFilter {
    /// 「他の」：元のカードを除く。
    pub other: bool,
    /// 「進化前の」。
    pub unevolved: bool,
    /// このターンにまだ攻撃していない。
    pub not_attacked: bool,
    /// 「【…】を持つ」（`Keywords::NONE` は any）。
    pub keywords: Keywords,
    /// 「元のコストn以上の」（コスト変更を参照しない） [rule:cond.original-cost]。
    pub min_original_cost: Option<u8>,
    /// 「（タイプ）・フォロワー」（`Tribes::NONE` は any）。
    pub tribe: Tribes,
}

/// 効果の段が働く相手。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// 能力の選択の枠 `n` で選んだものすべて。
    Chosen(usize),
    /// 能力のすべての選択の枠で選んだ場のカードすべて（(card:10151310)）。1段で同時に働く [rule:lastword.destroyed-order]。
    /// 手札の選択には使わない（記録の当て先を持たない）。
    AllChosen,
    /// 能力を持つカード（これ）。
    This,
    /// 今の段のまとまりが出したユニット（「それ」）：1つの文（【モード】なら1つの選択肢）の段のうち、まだ読まれていないもの。
    /// まとまりを読む段はまとまりを終わらせず、次に出す段が新しいまとまりを始める [rule:referent.same-sentence]。
    Summoned,
    EnemyFollowers,
    /// 相手の場にいるフォロワーから無作為にn枚：段が解決するときに引く、生きている相手のフォロワーn枚（重複なし）。
    /// オーラと潜伏は守らない [rule:random.distinct]。
    RandomEnemyFollowers(u8),
    /// 相手の場のフォロワーのうち、選択の枠 `slot` が選んだものを除いたn枚をランダムに選ぶ。
    /// 枚数と重複の扱いは `RandomEnemyFollowers` と同じ。
    RandomEnemyFollowersNotChosen(usize, u8),
    /// 自分の場にいるフォロワーから無作為にn枚（場にいればこれも含む）。
    RandomAllyFollowers(u8),
    /// 自分の場の超進化済みのフォロワーから無作為にn枚（これも含む）。
    RandomAllySuperEvolved(u8),
    /// 自分の場のフォロワー全部（これも含む）。
    AllyFollowers,
    /// 自分の場の別のフォロワー全部。
    OtherAllyFollowers,
    /// 自分の場にいる進化前のフォロワー全部（これも含む）。
    AllyUnevolvedFollowers,
    /// 「自分の場の他の（クラス）・フォロワーすべて」（これは除く）。
    OtherAllyFollowersOfClass(Class),
    /// 「自分の場の指定タイプのフォロワーすべて」（これも含む）。
    AllyFollowersOfTribe(Tribes),
    /// 「自分の場のカードXすべて」。カードXの場の生きているユニット、古い順。
    AllyNamed(CardId),
    /// 場のフォロワーすべて（両方の側、これも含む）。
    AllFollowers,
    /// 「場の（タイプ）でないフォロワーすべて」（両方の側） [rule:choose.non-type-all-both-sides]。
    AllFollowersNotOfTribe(Tribes),
    /// 場の別のフォロワー全部（両方の側、これは除く）。
    OtherFollowers,
    /// 「場のアミュレットすべて」（両方の側）。
    AllAmulets,
    /// `Trigger::AllyFollowerEnters` を働かせた、場に出たフォロワー（「それ」）。
    Entering,
    /// 今の段のまとまりが加えた・引いた手札のカード（「…を引く。それのコストを…」の「それ」）。
    /// まとまりの終わり方は `Summoned` と同じ [rule:referent.same-sentence]。`Value::AddedCost` は能力全体を合計する。
    Added,
    /// 同じ発動（能力の働かせ方）の、この能力より前の能力が加えた・引いた手札のカード。発動をまたがない。
    /// (card:10514110) の【超進化時】の「それ」が、同じ超進化の【進化時】で加えたコピーを指す [rule:referent.evolve-and-super]。
    /// 同じ能力の中の「それ」は `Added`。
    AddedThisActivation,
    /// 「交戦相手」：これが攻撃しているフォロワー（【攻撃時】の能力の中で）。
    Engaged,
    /// 場で体力が最大のフォロワー全部：両方の場の生きているフォロワーのうち、今の体力が場で最大のもの（同点はすべて） [rule:damage.highest-life-followers]。
    MaxLifeFollowers,
    /// 体力が最大のリーダー全部：今の体力が大きい方のリーダー（同じなら両方 [rule:damage.highest-life-leaders]）。
    MaxLifeLeaders,
    /// 相手の場で攻撃力が最大のフォロワーから無作為にn枚：今の攻撃力が最大の、生きている相手のフォロワーから無作為にn枚（重複なし） [rule:random.highest-attack]。
    RandomEnemyMaxAtk(u8),
    /// 相手の場の【…】持ちのフォロワーから無作為にn枚。
    RandomEnemyFollowersWith(Keywords, u8),
    /// 相手の手札のフォロワー全部（手札のカード。バフは手札での攻撃力・体力を変える）。
    EnemyHandFollowers,
    /// 自分の手札のフォロワー全部（手札のカード）。
    AllyHandFollowers,
    /// 「相手の場の体力nのフォロワーすべて」（今の体力 == n）。
    EnemyFollowersWithLife(i32),
    /// 相手の場の体力の減っているフォロワー全部（今の体力 < 最大の体力 [rule:damage.damaged-follower]）。
    EnemyDamagedFollowers,
    /// 「相手の場の体力n以下のフォロワーすべて」。
    EnemyFollowersLifeAtMost(u8),
    /// 自分の場のアミュレット全部。
    AllyAmulets,
    /// 「自分の場の（タイプ）・アミュレットすべて」（(card:11053310)）：自分の場の、そのタイプを持つアミュレット全部（証拠はタイプ21）。
    AllyAmuletsOfTribe(Tribes),
    /// 「自分の場のカードXからランダムn枚」。
    RandomAllyNamed(CardId, u8),
    /// 「自分の場の（条件）フォロワーからランダムn枚」。
    RandomAllyWhere(AllyFilter, u8),
    /// 場の別のフォロワーから無作為にn枚（両方の側）。
    RandomOtherFollowers(u8),
    /// 自分の場にいる【ラストワード】持ちのカードから無作為にn枚（`Cond::OwnLastWordsCard` を参照）。
    RandomAllyWithLastWords(u8),
    /// 「自分の手札の（クラス）・カードすべて」。
    AllyHandCardsOfClass(Class),
    /// 「自分の手札の（タイプ）・スペルすべて」（マナリア・スペル。(card:10833110) の【進化時】）。
    /// `Tribes::NONE` は手札のスペルすべて。
    AllyHandSpellsOfTribe(Tribes),
    /// 「自分の手札すべて」。
    AllyHandCards,
    /// 同じ能力の前の段で `Effect::Remember` が覚えたもの（ランダムに選んだ後の「それ」）。
    Remembered,
    EnemyLeader,
    OwnLeader,
    /// 「リーダーすべて」。
    AllLeaders,
    /// 体力が最小のリーダー全部（同じなら両方） [rule:damage.lowest-life-leaders]。
    MinLifeLeaders,
    /// 自分の場の別のカード全部（(card:10371110)・(card:10373110)・(card:10374110)）。
    /// 解決中のカードを除いた、持ち主のフォロワーとアミュレット（古い順）。
    OtherAllyCards,
    /// 「相手の手札すべて」（(card:90044310)）：相手の手札のすべてのカード、左から。
    EnemyHandCards,
    /// 相手の場で交戦相手ではないフォロワーから無作為にn枚（(card:10263110)）：交戦相手のフォロワー（`Target::Engaged`）を除く。
    /// 交戦相手がいなければ、相手のどのフォロワーからも [rule:random.not-engaged]。
    RandomEnemyFollowersExceptEngaged(u8),
    /// 相手の場で攻撃力がn以下のフォロワーから無作為にX枚（(card:10364112)）：Xは2つ目の値（解決中の能力のX）。
    /// 今の攻撃力で判定する。
    RandomEnemyFollowersAtkAtMost(u8, Value),
    /// 「自分の手札の指定タイプのフォロワーすべて」（(card:10172130)）：`AllyHandSpellsOfTribe` のフォロワー版（`Tribes::NONE` は any）。
    AllyHandFollowersOfTribe(Tribes),
    /// 相手の場の、それと同名のフォロワー全部（(card:10334110)）。
    /// 同じ働かせ方の前の能力が選んだカードと同じ名前の、生きている相手のフォロワー（【超進化時】の「それ」が【進化時】で選んだものを指す [rule:referent.evolve-and-super]）。
    EnemySameNameAsChosen,
    /// 相手の場のフォロワー全部と相手プレイヤーのリーダー：フォロワーと相手のリーダーが1つの段で同じ効果を受ける（`Effect::Damage`：「…にXダメージ」） [rule:damage.followers-and-leader] か、
    /// 割りふりの余りを受ける（`Effect::SplitDamage`）。
    /// (card:10363210)・(card:10364122)・(card:90024310) がこの形 [rule:damage.distribute-with-leader]。
    EnemyFollowersAndLeader,
    /// 相手の場のフォロワー全部とリーダー全部（(card:10852120)）：相手のフォロワーと両方のリーダーが1つの段で効果を受ける [rule:damage.followers-and-all-leaders]。
    EnemyFollowersAndAllLeaders,
    /// 自分の場のフォロワー全部と自分のリーダー（(card:10402110)、(card:10404112)、(card:10411110)）。
    /// 1つの段で回復する [rule:damage.heal-followers-and-leader]。
    AllyFollowersAndLeader,
    /// 「自分の手札の（条件）・カードすべて」（(card:10114120)）。
    /// フィルターに適合する手札のすべてのカード（`CardFilter` を持つ `Target::AllyHandCards`）。ほかの手札の対象と同じく手札のカードの id。
    AllyHandCardsMatching(CardFilter),
    /// 「自分の手札の（条件）・カードからランダムn枚」（(card:10334120)）。
    /// フィルターに適合する手札のカードからn枚（重複なし）、段が解決するときに `Game` の乱数で引く。
    RandomAllyHandCardsMatching(CardFilter, u8),
    /// 「自分の場の（クラス）・フォロワー左から1枚」（(card:10423310)）：最も古いもの。
    LeftmostAllyFollowerOfClass(Class),
    /// 場の古い順の先頭n枚を対象にする（(card:11043310)）。
    LeftmostAllyFollowers(u8),
}

/// 「進化／超進化」（効果が与えられる2つの進化）。「超進化するのではなく進化する」はこの型の積で書ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EvolveKind {
    Evolve,
    SuperEvolve,
}

impl EvolveKind {
    pub const fn is_super(self) -> bool {
        matches!(self, EvolveKind::SuperEvolve)
    }
}

/// 能力の選択肢からランダムに選んだ結果を、誰が知るか [rule:visible.random-option] [rule:visible.random-option-hidden]。
///
/// 見え方はカードで決まり、効果文からは読めないので、スクリプトが選ぶ。既定値は無い。`RandomOptions` が使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OptionReveal {
    /// 選んだ結果がどれも見えるか、働いた能力を示す表示（詳細のグレーアウト）がある。両者が知る。
    Both,
    /// 結果の見えない選択肢を持ち、働いた能力を示す表示も無い。持ち主だけが知る。
    Owner,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    Seq(Vec<Effect>),
    /// 「…なら、X。」は、条件が成り立てば中の効果を働かせる。成り立たなければ何もしない。
    If(Cond, Box<Effect>),
    /// 「…なら、X。そうでないなら、Y。」／「X。【…】XではなくY。」の形。答えが2つある1つの文。
    /// 条件は段の始まりで1度だけ読み、1つの支流だけが働く。
    /// `Seq([If(c, X), If(Not(c), Y)])` はXの後に2つ目の条件を読むので、Xが副作用で条件(c)を変えるとYも働いてしまう（そこが違う）。
    /// 文面が1つの条件に2つの答えを持つ所に書く（アーティファクトの変身の表、(card:10424120) など）。
    IfElse(Cond, Box<Effect>, Box<Effect>),
    /// 「その後、…」。中の効果を働かせる。
    /// ターン終了時の能力では、その中の条件は働くときに判定し、ほかはターン終了を押した時点で決める [rule:turn-end.settled] [rule:resolve.afterwards]。
    Afterwards(Box<Effect>),
    Damage(Target, Value),
    /// 対象の全部にX点を割りふる：対象を場の並び（古い順）に、それぞれ今の体力まで与え、残りを最後のものに与える [rule:damage.distribute]。
    /// 対象が無ければ何もしない。
    /// 対象にリーダーを含む形（`Target::EnemyFollowersAndLeader`）では、残りはリーダーへ [rule:damage.distribute-with-leader]。
    SplitDamage(Target, Value),
    /// +攻撃力／+体力（体力は最大値も上げる）。
    Buff(Target, i32, i32),
    /// 値を段の始まりで1度だけ計算する `Buff`（「これは+X/+Xする」）。
    BuffX(Target, Value, Value),
    /// 手札のカードの攻撃力と体力を交換する（手札での増減を含めた今の値どうし）。
    /// 場のユニットには働かない（この文面は手札で働く能力だけが持つ）。
    SwapStats(Target),
    Grant(Target, Keywords),
    Heal(Target, Value),
    /// 「〜を上限まで回復」。
    HealToFull(Target),
    /// 「…n枚」の `card` を持ち主の場に出す。
    /// nを `Value` にするのは、「n枚ではなくm枚」という文面を、条件を1度だけ読む1つの段（`Value::when`）にするため。
    /// 段の始まりで1度だけ読む（0以下なら何もしない）。
    Summon(CardId, Value),
    /// 「…n枚」の `card` を相手の場に出す（枚数 `Value` については `Summon` と同じ）。
    SummonForOpponent(CardId, Value),
    /// 「…n枚を自分の手札に加える」（枚数 `Value` については `Summon` と同じ）。
    AddToHand(CardId, Value),
    /// 「…n枚を引く」：n枚を引く。デッキが空ならゲームが終わり（相手プレイヤーの勝ち）、引くのも止まる。
    /// nを `Value` にするのは、「X枚を引く」や「n枚を引くのではなくm枚を引く」のとき、段の始まりで枚数を1度だけ決定できるようにするため（0以下なら何もしない）。
    Draw(Value),
    /// フィルターに適合するデッキのカードをn枚まで引く（条件に合うカードを集まりから一様に選ぶ）。
    /// デッキが足りなくても負けない [rule:draw.conditional-none]。
    DrawFiltered(CardFilter, u8),
    RaiseMaxPp(u8),
    /// 「自分のPPをn回復」：PPの最大値まで [rule:zones.pp-recover-cap]。回復値 `Value` については `Draw` と同じ。
    RecoverPp(Value),
    /// 「〜は（超）進化する」：対象ごとに古い順に、効果による進化（EP・SEPを使わず、【進化時】・【超進化時】は働かない [rule:evolve.by-effect-free]）。
    /// 「これは進化する」は `EvolveTargets(This, EvolveKind::Evolve)`、「これは超進化する」は `EvolveTargets(This, EvolveKind::SuperEvolve)`（同じ1つの形）。
    EvolveTargets(Target, EvolveKind),
    /// 「破壊」：ラストワードが働く。超進化したユニットは自分のターンには破壊されない。
    /// 解決中のカードがクレストなら、リーダーエリアから取り除く（墓場は増えない） [rule:crest.destroyed-no-graveyard]。
    Destroy(Target),
    /// 「消滅」：ラストワード無しで、墓場にも行かずに取り除く [rule:leave.banish]。
    Banish(Target),
    /// 手札のコストが最小のカードから1枚を乱数で消滅させる（(card:90061140)）：今のコストが最小の手札のカードから1枚を乱数で選び、消滅させる [rule:leave.banish-hand]。
    /// 手札が無ければ何もしない。
    BanishCheapestHandCard,
    /// 「…をn回行う」。中の効果をn回働かせ、ランダムの対象を選び直す [rule:random.repeat-redraw]。
    Repeat(u8, Box<Effect>),
    /// 「…をX回行う」：Xを段の始まりで1度だけ計算する `Repeat`（負なら0）。文面の「X枚を引く」はこれではなく `Draw(X)`。
    RepeatX(Value, Box<Effect>),
    /// 【モード】の選択肢。能力の `ChoiceFilter::Mode` の枠で選んだ選択肢ごとに、文面の順に働かせる [rule:mode.text-order]。
    /// 選択肢の中で対象を選んではいけない。
    Modes(Vec<Effect>),
    /// 「それを捨てる」：選択の枠 `n` で選んだ手札のカードを左から捨てる。
    /// 何も選んでいなければ何もしない（ファンファーレはそれでもプレイできる） [rule:discard.fanfare-noop]。
    Discard(usize),
    /// 自分の手札を全部捨てる。
    DiscardHand,
    /// 「…を手札に戻す」：場のユニットを新しいカードとして持ち主の手札に戻す。
    /// 手札が埋まっていれば、ラストワード無しで墓場に送る [rule:bounce.new-card] [rule:zones.hand-limit]。
    ReturnToHand(Target),
    /// 選択の枠 `n` で選んだ手札のカードの「それを自分の場に出す」（プレイではない：【ファンファーレ】も【コンボ】も無い。場に出たときの能力は働く）。
    /// 場が埋まっていれば手札に残る [rule:enter.fanfare-play-only] [rule:zones.board-overflow-kept]。
    PutFromHand(usize),
    /// 「その中の…すべてを自分の場に出す」：`target` の手札のカードのうち `filter` に適合するものを、手札の左から自分の場に出す（プレイではない [rule:enter.fanfare-play-only]）。
    /// 場が埋まっていれば残りは手札に残る [rule:zones.board-overflow-kept]。引いたカードが燃えたときは対象に無い [rule:draw.summon-drawn]。
    PutOnBoard(Target, CardFilter),
    /// 選択の枠 `n` で選んだ手札のカードの「それをデッキに戻す」。
    /// 何も選んでいなければ何もしない（ファンファーレはそれでも出せる） [rule:hand-to-deck.choose]。
    HandToDeck(usize),
    /// 能力を順に1つずつ働かせる。ユニットは次の選択肢を `Unit::seq_step` に、クレストは働いた選択肢を `Crest::options_used` に記録する。
    /// 最後の番号の後は（1）へ戻る [rule:amulet.sequential] [rule:amulet.sequential-end] [rule:crest.sequential]。
    InTurn(Vec<Effect>),
    /// まだ働いていない選択肢のうち最初の能力を働かせる（(card:11033312)）。
    /// 働いた選択肢はユニット・クレストの `options_used` に記録する。
    /// すべて働いた後は何もしない [rule:crest.sequential]。
    NextUnusedOption(Vec<Effect>),
    /// 「自分の手札左からn枚のコピー1枚ずつを（非公開で）自分の手札に加える」 [rule:copy.hand-left]。
    CopyHandLeft(u8),
    /// 相手の手札から無作為にn枚を選び、そのコピーを1枚ずつ、公開せずに自分の手札へ加える（重複なし。コピーは元の変化を持つ。`Target::Added` が「それ」 [rule:copy.enemy-hand-random]）。
    CopyEnemyHand(u8),
    /// 相手のデッキのカードからn枚をランダムに選び、そのコピーを1枚ずつ、公開せずに自分の手札へ加える（重複なしのデッキのカード。相手のデッキは変わらない [rule:copy.enemy-deck-random]）。
    CopyEnemyDeck(u8),
    /// 「自分のデッキの（条件）からランダムn枚（`distinct`：n種類）を自分の場に出す」：プレイではない（【ファンファーレ】は無い）。
    /// `Target::Summoned` が「それ」。場が埋まれば残りはデッキに残る [rule:zones.board-overflow-kept]。
    SummonFromDeck {
        filter: CardFilter,
        count: u8,
        distinct: bool,
    },
    /// 「ターン終了まで、+n/+0する」（場のユニットだけ）。
    BuffUntilEndOfTurn(Target, i32),
    /// 「ターン終了まで、〜を持つ」（場のユニットだけ）。
    GrantUntilEndOfTurn(Target, Keywords),
    /// 「相手のターン終了まで、〜を持つ」（場のユニットだけ）。次の相手のターンの間だけ働く [rule:grant.until-opponent-turn-end]。
    /// 切れる段階は [rule:grant.until-opponent-turn-end]。
    GrantUntilOpponentTurnEnd(Target, Keywords),
    /// 「〜を失う」。
    Lose(Target, Keywords),
    /// 「それは能力すべてを失う」（場のユニット）：印刷された能力が働かなくなり、キーワードと付与された能力を失う。
    /// ステータスの変化は残り、後からの付与は働く [rule:silence.scope] [rule:silence.keeps-buffs] [rule:silence.later-grants]。
    LoseAbilities(Target),
    /// 「それは…に変身する」（場のユニット）。ユニットは場を離れずに、場の同じ位置で新しいカードになる（ラストワードも「場に出たとき」も無い）。
    /// ダメージ、効果、このターンの攻撃は引き継がない [rule:transform.definition] [rule:transform.not-leave]。
    Transform(Target, CardId),
    /// 相手のリーダーが受けるダメージを+nする（重なる） [rule:damage.taken-plus-one-stacks]。
    RaiseEnemyLeaderDamageTaken(u8),
    /// これのカウントを±nする（カウントダウンの無いユニットは変わらない。0になれば破壊される）。
    /// これを-XカウントするためにXを `Value` にしている（(card:10362210)・(card:10363210) の【アクト】、X = クレストの数）。
    AddCountdown(Value),
    /// 「…のカウントを±nする」（カウントダウンの無いユニットは変わらない。0になれば破壊される）。
    AddCountdownTo(Target, i8),
    /// 「それのコストをnにする」（手札のカード）。
    SetCost(Target, u8),
    /// 「それのコストを±nする」（手札のカード。中の値は負になってよく、見せるのと払うのは0 [rule:cost.negative]）。
    ModifyCost(Target, i8),
    /// ターンが終わるまで、そのコストを±nする（手札のカード。変化は `SetCostUntilEndOfTurn` と同じくそのターンで終わる。`ReserveState::temp_cost_mod` を参照）。
    /// 受けるたびに重なる。
    ModifyCostUntilEndOfTurn(Target, i8),
    /// ターンが終わるまで、そのコストをnにする（手札のカード。`ReserveState::temp_cost_mod` を参照 [rule:cost.temp-set-then-mod]）。
    SetCostUntilEndOfTurn(Target, u8),
    /// 自分のデッキのカードのコストを全部半分にする（`Player::deck_cost_halvings`） [rule:cost.halve-deck]。
    HalveDeckCosts,
    /// 「それは「…」を持つ」：ユニット（か、それを場に持ち込む手札のカード。(card:10272310)）が、このカードのn番の能力を自分のテキストとして得る。
    /// 場のテキストは自分のトリガーで働く：【ラストワード】のテキストは `Trigger::Granted`、ターン終了時のテキストは `Trigger::GrantedOwnTurnEnd`・`GrantedOpponentTurnEnd`・`GrantedTurnEnd`。
    /// このカード自身では働かず、その中の「自分」「これ」は受け取ったカードから読む [rule:text.works-as-holder]。
    GrantText(Target, u8),
    /// ラストワードを失う効果。
    /// 印刷されたものと付与されたラストワード（場のユニットと手札のカード。手札のカードはプレイしても失ったまま [rule:grant.lose-lastword]）。
    LoseLastWords(Target),
    /// 「自分は（クレスト名）を持つ」（`enemy` は「相手は…を持つ」）。同じクレストを2つ持つことはない [rule:crest.no-duplicate]。
    /// クレストのカウントダウンは【カウントダウン_n】から始まる。
    GainCrest {
        crest: CardId,
        enemy: bool,
    },
    /// 「自分の（クレスト名）のカウントを±nする」（0になれば取り除かれ、ラストワードが続く）。
    AddCrestCountdown(CardId, i8),
    /// 「クレストすべてを消滅」：両方のプレイヤーのクレストが消える（ラストワードは働かない [rule:crest.banish-all]）。
    BanishAllCrests,
    /// クレストか場のユニットの、自分のターンに1回だけ働く能力：持ち主のターンごとに高々1回働き、相手のターンには働かない [rule:crest.once-per-own-turn]。
    OncePerTurn(Box<Effect>),
    /// 「自分の【コンボ】を+nする」：数そのものを上げるので、このターンの後の判定にも反映される [rule:combo.plus-one]。
    AddCombo(u8),
    /// この手札のカードの「これは…に変身する」。
    /// 新しいカードになる（新しい同一性、手札での変化は無し、このターンにもう一度融合できる [rule:fusion.again-after-transform] [rule:transform.in-hand-new]）。
    TransformInHand(CardId),
    /// 「信仰値を-nして、…」。このカードに紐づく【信仰】から払って続く文を働かせる。n未満なら何も起きず、値もそのまま [rule:faith.spend]。
    /// 紐づく信仰が無ければ払わない [rule:faith.linked-absent]。
    PayFaith {
        cost: u8,
        then: Box<Effect>,
    },
    /// 「自分の信仰は「…」を持つ」：このカードに紐づく【信仰】に、このカードのn番の能力がずっと加わる。
    /// もう一度与えれば重なる [rule:faith.granted-stack]。
    /// 能力は本来のトリガーを持ったまま `AbilityHome::Faith` の印を持ち、カードからではなく信仰からだけ働く。
    /// 紐づく信仰が無ければ何もしない [rule:faith.linked-absent]。
    GrantFaith(u8),
    /// 自分のリーダーの最大体力をnにする（体力がそれより上ならそこまで下がる）。
    SetOwnLeaderMaxLife(i32),
    /// 相手のターンが終わるまで、自分のリーダーは1以上のダメージを受けない [rule:damage.leader-zero-shield]。
    ShieldOwnLeaderUntilOpponentTurnEnd,
    /// 自分の手札のカードの奥義ゲージを全部+n（`ReserveState::evolutions_seen`）。
    AddGaugeToHand(u8),
    /// このバトルで破壊された、タイプで絞った自分のフォロワーから、ランダムにn種類を選び、それぞれと同名のカードを1枚ずつ、公開せずに自分の手札へ加える。
    /// 加えるのは新しいカード（`Target::Added` [rule:count.destroyed-same-name-new]）。
    AddDestroyedCopies {
        tribe: Tribes,
        count: u8,
        distinct: bool,
    },
    /// `Target` のユニット（今解決する。ランダムに選ぶものも含む）を、同じ能力の後の段のために覚える（`Target::Remembered`）：ランダムに選んだ1枚を進化させ、そのあと+1/+1する、など。
    Remember(Target),
    /// 「自分の手札からランダムn枚をデッキに戻す」（手札が少なければその分）。
    RandomHandToDeck(u8),
    /// 自分の手札を全部デッキに戻す（`Value::ReturnedCount` に数える）。
    HandAllToDeck,
    /// 名指しのカードをn枚、自分のデッキに加える。
    AddToDeck(CardId, u8),
    /// 「カードA・カードBからランダム1枚を（相手の）場に出す」。
    SummonOneOf {
        cards: [CardId; 2],
        enemy: bool,
    },
    /// このバトルで破壊された自分のアミュレットのうち、元のコストがn以下で【ラストワード】を持つものから、ランダムにn種類を選び、それぞれと同名のカードを1枚ずつ自分の場に出す。
    /// `highest_cost`：ほかの条件が残したカードのうち、元のコストが最大のものだけを候補に残す（(card:10162130)）。
    SummonDestroyedAmulets {
        max_cost: u8,
        last_words: bool,
        count: u8,
        distinct: bool,
        highest_cost: bool,
    },
    /// 【ネクロマンス_n】。持ち主の墓場がn以上ならnを使って続く文を働かせる（選べない [rule:necromance.forced]）。足りなければ何も起きない。
    Necromancy {
        cost: u8,
        then: Box<Effect>,
    },
    /// 【リアニメイト_n】：
    /// 持ち主がこのバトルで失ったフォロワー（元のコストn以下で最大、同点はランダム、繰り返しの分だけ重く）の新しいコピーを、死者でもあるものとして出す [rule:reanimate.definition]。
    /// 場が埋まっていれば、選んだフォロワーは一度現れてすぐ消滅する [rule:zones.board-overflow-created]。
    /// `Target::Summoned` が「それ」（あふれたときは積まない）。
    Reanimate(u8),
    /// 「自分の墓場を+nする」。
    AddCemetery(u8),
    /// 「自分のEPをn回復」（始めのEPまで） [rule:zones.ep-recover-cap]。
    RecoverEp(u8),
    /// それを消滅させ、そのコピーを自分の場に出す：コピーはダメージと効果を持ち [rule:copy.inherits]、新しいカードとして持ち主の場に出る。
    /// 場が埋まっていればすぐ消滅する。
    StealCopy(Target),
    /// 付与されたラストワードの中の、これと同じ名前のカードを1枚、自分の場に出す効果：死んだユニットのカード。
    SummonDeadCard,
    /// 「自分の（クレスト名）を破壊」。取り除き、ラストワードが続く [rule:crest.destroy-by-effect]。
    DestroyOwnCrest(CardId),
    /// 対象はn回スペルブーストする：`Target` の手札のカードのスペルブーストの回数をn上げ、その【スペルブースト時】の能力をn回、処理待ちに積む [rule:spellboost.n-times-order]。
    Spellboost(Target, Value),
    /// 「自分の場の土の印を+nする」：土の印のアミュレットが自分の場にあるならその数を+nし、無ければ `token`（(card:90031210)）を場に出してその印をnにする [rule:earth-sigil.add]。
    /// 場が埋まっていて出せないときは何も起きない [rule:zones.board-overflow-created]。
    AddEarthSigils {
        token: CardId,
        count: u8,
    },
    /// 「自分の場の証拠を-nして、…」：自分の場のその種類の印の数をn減らし、0になったら破壊する（破壊なので墓場が増え、ラストワードが働く）[rule:evidence.subtract]。
    /// 印が無いかnに足りなければ何も起きず、続き（`then`）も働かない。0になったときは破壊してから続きを働かせる。
    ConsumeSigil {
        kind: SigilKind,
        count: u8,
        then: Option<Box<Effect>>,
    },
    /// 【土の秘術_n】：自分の場の土の印がn以上ならn消費して `then` を実行する。足りなければ何もしない。
    /// 選ばずに必ず消費する（選択肢にしない） [rule:earth-rite.definition] [rule:earth-rite.forced]。
    EarthRite {
        cost: u8,
        then: Box<Effect>,
    },
    /// 相手プレイヤーは自身のデッキからn枚引く（(card:10832110)）：相手のふつうのドロー。
    /// その「これを引いたとき」と「持ち主がドローしたとき」は働く [rule:draw.when-drawn-by-opponent]。
    /// デッキが空なら相手の負け。手札が埋まっていればカードは手札に加わらず墓場を増やす [rule:zones.hand-limit]。
    DrawForOpponent(u8),
    /// 相手のリーダーの最大体力を-nする（(card:10534112)）。
    /// 最大値は0で止まり、今の体力がそれより上ならそこまで下がる [rule:stats.leader-max-life] [rule:stats.leader-max-life-zero]。
    LowerEnemyLeaderMaxLife(u8),
    /// 自分の場のフォロワー全部の攻撃力と体力が2倍になる（(card:10233312) の【土の秘術_10】）。
    /// それぞれの今の攻撃力・体力と同じだけ足し、体力の分は最大値も上げる [rule:stats.double]。
    DoubleStats(Target),
    /// 「下記の能力からランダムn個の能力が働く」（(card:10532310)）：重複なしのn個の選択肢を `Game` の乱数で引き、文面の順に働かせる [rule:random.two-options]。
    /// 選んだ結果を誰が知るかは `OptionReveal` で選ぶ。見え方はカードで決まる [rule:visible.random-option] [rule:visible.random-option-hidden]。
    RandomOptions(OptionReveal, u8, Vec<Effect>),
    /// 自分の場のフォロワーが1体ずつ、自分のデッキにいるフォロワーからランダムに選んだ1枚のコピーに変身する（(card:10533310)）：フォロワーごとに別々に引く。
    /// デッキは減らず、「場に出たとき」の能力は働かない [rule:transform.deck-copy-no-decrease] [rule:transform.no-enter-triggers]。
    TransformAllToDeckFollower,
    /// 「自分のPPをn消費して、…」（(card:10934110) の【融合】したとき）：使えるPP（有効化したエクストラPPの権利を含む）がn未満なら何もしない。
    /// カードをプレイするときと同じく、今のPPが足りなければ有効化した権利を使う [rule:fusion.extra-pp-cost]。
    /// 足りなければ消費もしないので、PPが1のときの融合ではその1が残る。
    PayPp {
        cost: u8,
        then: Box<Effect>,
    },
    /// 合計が信仰値になるようランダムに分けたX/Y/Z（(card:90034330)）：解決中のカードに紐づく【信仰】の1点ずつを、X/Y/Zのどれかにランダムに割り当てる。
    /// 取り分は `Value::FaithSplit` が読む [rule:faith.random-split]。紐づく【信仰】が無いか0なら3つとも0 [rule:faith.linked-absent]。
    SplitFaith,
    /// 相手の場にいるフォロワーから無作為にX枚を破壊（(card:10811110)）。
    /// 段が解決するときに選ぶ、生きている相手のフォロワーX枚（重複なし。`Target::RandomEnemyFollowers` と同じくオーラと潜伏は守らない）。
    /// Xが0以下なら何も壊さない [rule:cond.marlon-x]。
    DestroyRandomEnemyFollowers(Value),
    /// 自分のデッキにいるフォロワー全部に+n/+n（(card:10714112)）：この時点の持ち主のデッキのすべてのフォロワーのカードに+攻撃力／+体力。
    /// 名指しのデッキのカードへの `Effect::Buff` と同じ [rule:deck.buff-followers]（デッキのカードは `ReserveCard`）。
    /// デッキのカードは一度も引かれていない間は固有の同一性を持たないので、`Target` を通さずにデッキに直接働く。
    BuffDeckFollowers(i32, i32),
    /// 「自分のデッキから（条件）をn種類引く」（(card:10574120) の【超進化時】）：`DrawFiltered` と同じで、n枚の名前がすべて違わなければならない（デッキの名前が少なければ少なく）。
    /// どのドローもふつうのドロー（`Target::Added` が「それ」）。
    DrawFilteredDistinct(CardFilter, u8),
    /// 自分の手札の…を選び、そのコピーを1枚、自分の場に出す（(card:10572110)）：選択の枠nで選んだカードのコピーが新しいカードとして場に出る（元は手札に残る）。
    /// プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く。コピーは手札での変化を持つ [rule:hand-to-board.copy]。
    CopyChosenToBoard(usize),
    /// それと同じ名前のカードを1枚、公開せずに自分の手札へ加える（(card:90074320)）：選択の枠nで選んだカード（場のユニット）の新しいカード。
    /// `ctx` に記録する（`Target::Added`、`Value::AddedCost`）。
    /// 手札が埋まっていれば手札に加わらず墓場を増やす [rule:count.destroyed-same-name-new]。
    AddChosenCardToHand(usize),
    /// 下記の能力のうち、まだ働いていないものから1つをランダムに選んで働かせる（(card:10574110)）：まだ働いていない選択肢を1つ `Game` の乱数で引いて働かせる。
    /// 元のカードはどれが働いたかを覚える（`Unit::options_used`・`Crest::options_used`）。
    /// すべて使えば何も起きない [rule:random.unused-option] [rule:random.unused-option-per-card]。
    /// 働いた選択肢は詳細のグレーアウトで両者に見える [rule:visible.random-option] ので、結果はいつも公開（`pick_public`）。
    RandomUnusedOption(Vec<Effect>),
    /// 相手のターンが終わるまで、そのコストを±nする（(card:90044310)）：手札のカード。
    /// 変化は相手のターンの終わりの後に終わる（`ReserveState::opp_turn_cost_mod`） [rule:cost.opponent-hand-until-their-end]。
    /// 作ったターンで終わる `ModifyCostUntilEndOfTurn` とは終わる時点が違う。
    ModifyCostUntilOpponentTurnEnd(Target, i8),
    /// 自分のクレストのカウントを全部±nする（(card:90064310)）：持ち主のクレストそれぞれ（0になれば取り除かれ、ラストワードが続く）。
    /// 信仰はクレストではない。
    AddAllCrestCountdown(Value),
    /// 「それは攻撃力/体力がnになる」（(card:10113110)、(card:10132320)、(card:10364110)）。
    /// 値そのものを決めるので、「+された」ではない [rule:stat-up.set-not-plus] [rule:stat-down.set-not-minus]。
    /// `None` の側はそのまま。
    /// 攻撃力は何であっても `n` になり、体力は今の体力と最大値の両方が `n` になる [rule:stats.set-life]。
    /// ステータスの変化の後と同じく、破壊の判定が続く。
    SetStats {
        target: Target,
        atk: Option<Value>,
        life: Option<Value>,
    },
    /// 「これのコピーn枚を自分の場に出す」（(card:10333110)）。
    /// 対象それぞれの今の状態（ダメージ、ステータスの変化、付与された能力）のn枚のコピーが、このターンの新しいカードとして持ち主の場に出る [rule:copy.inherits]。
    /// プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:copy.self-to-board]。
    /// このターンに攻撃・アクトしたかは写さない [rule:copy.no-attack-state]。場が埋まっていればコピーはすぐ消滅する。
    /// 枚数を `Value` にするのは、「コピー2枚」を1つの段にするため（`Summon` と同じく段の始まりで1度だけ読む）。
    /// `Target::Summoned` が「それ」。
    CopyToBoard(Target, Value),
    /// 場で消滅したフォロワー（`Ctx::gone` の全体の姿）のコピーを1枚、自分の場に出す（(card:11064120)）。
    /// 消滅する直前の状態（ダメージ・ステータスの変化・付与された能力）を引き継いだ新しいカードが場に出る [rule:copy.inherits] [rule:copy.banished]。
    /// プレイではないので【ファンファーレ】は働かず、「これが場に出たとき」は働く [rule:copy.self-to-board]。場が埋まっていれば出た直後に消滅する。
    /// 消えたユニットが無ければ何もしない。
    CopyBanishedToBoard,
    /// 相手のリーダーの最大体力をnにする（(card:90004310)）：今の体力がそれより上ならそこまで下がる（`SetOwnLeaderMaxLife` と同じ読み） [rule:stats.leader-max-life]。
    SetEnemyLeaderMaxLife(i32),
    /// 「自分のデッキの（条件）カードのコストを±nする」（(card:10334120)）：`HalveDeckCosts` と同じく、この時点でデッキにあるカードに働く [rule:cost.deck-mod-and-halve]。
    /// 変化はカードの今のコストにかかり、引いた後も残る（`ReserveState::deck_cost_add`）。
    ModifyDeckCosts {
        filter: CardFilter,
        n: i8,
    },
    /// 自分のデッキで重複するカードを、名前ごとに1枚だけ残して消滅させる（(card:10303210)）：残した1枚以外を消滅させる（墓場もラストワードも無い） [rule:deck.dedupe]。
    /// `Cond::DeckHighlander` と同じく名前で重複を判定する。
    /// 同名の組にカードIDか状態の違いがあれば、残す1枚をランダムに選ぶ。
    /// カードIDも状態も同じなら、乱数を使わず個体IDが最小のカードを残す。
    DedupeDeck,
    /// 自分のリーダーが【バリア】を得る（(card:10362210)）：リーダーのバリアは1回のダメージを0にし、そのとき失う [rule:damage.leader-barrier]。
    /// ほかに取り除くものが無いので、働くまでターンをまたいで残る。
    GrantLeaderBarrier,
    /// 【直接召喚】：デッキのこのカードを場に出す。
    /// `Trigger::DeckOwnTurnStart`・`DeckOwnTurnEnd` の能力だけが書く目印で、`Game::direct_summon` が読む。単独では解決しない。
    DirectSummon,
    /// 範囲からランダム1枚にnダメージ（`Trigger` の例は(card:10404110)）。
    /// (card:10524110) も使う。フォロワーとリーダーを同じ確率で選ぶ 《カードQ&A:10404110》。
    DamageRandom {
        pool: RandomDamagePool,
        amount: i32,
    },
    /// 「自分のSEPをn回復」（始めのSEPまで） [rule:zones.sep-recover-cap]。
    RecoverSep(u8),
    /// 自分のデッキのカードのうち適合するものすべてを消滅。枚数は `Value::DeckBanishedCount`。
    BanishDeck(DeckBanish),
    /// 破壊済みフォロワーの記録からランダムにn枚（`distinct`：n種類）を選び、同じカードを持ち主の場に出す（(card:10903210)）。
    /// プレイではない。
    SummonDestroyedFollowers {
        count: u8,
        distinct: bool,
    },
    /// 破壊済みフォロワーの記録のうち印刷コストが最大のものから1枚を選び、同じカードを持ち主だけが知る形でデッキに加える（(card:10901310)）。
    AddDestroyedHighestCostToDeck,
    /// 自分の手札とデッキの `from` すべてを `into` に変身させる（(card:10741310)）。
    /// カードの変化は引き継がず、同じ位置に新しいカードとして置く [rule:transform.in-hand-new]。枚数は持ち主だけが知る。
    TransformHandAndDeck {
        from: CardId,
        into: CardId,
    },
    /// 選択の枠nで選んだ手札のカードを、相手のデッキの1枚をランダムに写した種類に置き換える（(card:10602210)）。
    /// 相手のデッキは変わらない。変化はコピーせず、カードの種類だけを写す [rule:transform.in-hand-new]。
    TransformChosenToEnemyDeckCopy(usize),
    /// 解決中のカードの【ファンファーレ】の能力をもう一度実行する（(card:10604110)）。
    /// そのカードの `Trigger::Fanfare` の能力を、もう一度この段で働かせる [rule:enter.activate-again]。
    ActivateOwnFanfare,
    /// 自分のデッキを決まったカードの並びに置き換える [rule:deck.replaced]。
    ReplaceDeck(Vec<CardId>),
    /// デッキ切れで負ける代わりに勝つ状態にする [rule:zones.deck-out]。
    WinOnDeckOut,
    /// 手札の、名指しのカードではないものをすべて捨てる。
    DiscardHandExcept(CardId),
    /// 「自分の手札の（条件）・カードすべてを捨てる」（(card:11044110)）：フィルターに適合する手札のカードを左から捨てる。
    /// 捨てた枚数は `Value::DiscardedCount`。
    DiscardHandMatching(CardFilter),
    /// 手札の条件に適合するカードを1枚だけ乱数で捨てる（(card:11042310)・(card:11043110)）。
    /// 捨てたら `then` を働かせる。
    /// 候補と、その中のどれを選んだか、捨てたカードは持ち主だけが知る [rule:discard.hand-clue]。
    /// 相手には手札から墓場へ1枚動いたことだけが見える。
    /// 候補が無ければ何もしない（`then` も働かない）。
    DiscardRandomHandMatching {
        filter: CardFilter,
        then: Box<Effect>,
    },
    /// 相手リーダーの最大体力を切り上げで半分にし、今の体力がそれより上ならそこまで下げる（(card:11074110)）[rule:stats.leader-max-life]。
    HalveEnemyLeaderMaxLife,
}

impl Cond {
    /// 解決中の能力の前の段がしたこと（選んだもの・捨てたもの）を読むので、能力が働く前には決められない。
    pub fn reads_resolution(&self) -> bool {
        match self {
            Cond::Chose(_) | Cond::ChoseAlly(..) | Cond::DiscardedKind(_) => true,
            Cond::Not(inner) => inner.reads_resolution(),
            // ほかの条件は前の段を読まない。新しい条件を足したらここでコンパイルが止まる。
            Cond::Enhanced(_)
            | Cond::Overflow
            | Cond::SuperEvolving
            | Cond::MaxPpAtLeast(_)
            | Cond::OwnLeaderLifeAtMost(_)
            | Cond::SuperEvolveTurn
            | Cond::HandSpellsAtLeast(_)
            | Cond::OwnBoardAtLeast(_)
            | Cond::OwnSuperEvolvedFollower
            | Cond::OwnEvolvedFollower
            | Cond::ThisEvolved
            | Cond::ThisCostIs(_)
            | Cond::AttackingFollower
            | Cond::EngagedDamaged
            | Cond::SubjectOriginalCostIs(_)
            | Cond::HandTopOriginalCostsExceed(_)
            | Cond::AttackedLeaderLastTurn
            | Cond::RallyAtLeast(_)
            | Cond::OwnTurn
            | Cond::GaugeAtLeast(_)
            | Cond::ComboAtLeast(_)
            | Cond::ArtifactKindsAtLeast(_)
            | Cond::OwnFollowerOriginalCostAtLeast(_)
            | Cond::FusedCostAtLeast(_)
            | Cond::FusedKindsAtLeast(_)
            | Cond::DeckHighlander
            | Cond::OwnAmuletsAtLeast(_)
            | Cond::OwnCardOriginalCostAtLeast(_)
            | Cond::OwnCardsOfOriginalCostAtLeast { .. }
            | Cond::SubjectCostIn(_)
            | Cond::SubjectSuperEvolved
            | Cond::SubjectNamed(_)
            | Cond::SubjectClass(_)
            | Cond::HandSameCostAtLeast(_)
            | Cond::OwnLifeAboveEnemy
            | Cond::OwnLastWordsCard
            | Cond::SpellboostsAtLeast(_)
            | Cond::EnteredThisBattleNamedAtLeast(..)
            | Cond::OwnNamedOnBoard(_)
            | Cond::BothMaxPpAtLeast(_)
            | Cond::NoAllyFollowerAttackedThisTurn
            | Cond::ThisLifeAtMost(_)
            | Cond::ThisAtkLessThanLife
            | Cond::ThisAtkGreaterThanLife
            | Cond::ActedAmuletThisTurn(_)
            | Cond::SubjectHasKeyword(_)
            | Cond::HandCountAtLeast(_)
            | Cond::ThisSuperEvolved
            | Cond::BattleEvolvesAtLeast(_)
            | Cond::PlayedOriginalCostsInclude(_)
            | Cond::OtherCardOfOriginalCostOnBoard(_)
            | Cond::DeckHighlanderAtPlay => false,
        }
    }
}

/// ターン終了を押した時点で決めるもの。
/// `Effect::settled` が集め、押した時点で判定して `Ctx::settled` に持ち、解決するときに見直さない [rule:turn-end.settled]。
#[derive(Clone, Copy)]
pub(crate) enum Settled<'a> {
    /// 「…なら」などの条件。
    Cond(&'a Cond),
    /// ターン終了時の「信仰値を-nして」の、n払えるか [rule:turn-end.faith-pay-settled]。
    /// `node` は `Effect::PayFaith` の番地で、積んだ値を取り出すときに使う。
    FaithPay { node: &'a Effect, cost: u8 },
}

impl Settled<'_> {
    /// 積んだ値を取り出す番地。条件と `Effect::PayFaith` は効果の木構造の別々の位置にある。
    pub(crate) fn address(self) -> usize {
        match self {
            Settled::Cond(c) => core::ptr::from_ref::<Cond>(c) as usize,
            Settled::FaithPay { node, .. } => core::ptr::from_ref::<Effect>(node) as usize,
        }
    }
}

impl Value {
    fn settled<'a>(&'a self, out: &mut Vec<Settled<'a>>) {
        if let Value::If(c, a, b) = self {
            if !c.reads_resolution() {
                out.push(Settled::Cond(c));
            }
            a.settled(out);
            b.settled(out);
        }
    }
}

impl Effect {
    /// ターン終了時の能力が、ターン終了を押した時点で決めるもの：`Effect::If`・`Effect::IfElse`・`Value::If` の条件と、`Effect::PayFaith` で払えるか。
    /// 決まった順に返す。`Effect::Afterwards` の中のものと、前の段を読むものを除くすべて [rule:turn-end.settled]。
    pub(crate) fn settled(&self) -> Vec<Settled<'_>> {
        let mut out = Vec::new();
        self.collect_settled(&mut out);
        out
    }

    /// ターン終了時の能力が、ターン終了を押した時点で決める条件を、決まった順に返す。
    /// 払えるか（`Effect::PayFaith`）は条件ではないので含まない [rule:turn-end.settled]。
    pub fn settled_conds(&self) -> Vec<&Cond> {
        self.settled()
            .into_iter()
            .filter_map(|settled| match settled {
                Settled::Cond(c) => Some(c),
                Settled::FaithPay { .. } => None,
            })
            .collect()
    }

    /// 直下の入れ子の効果。
    pub fn nested(&self) -> Vec<&Effect> {
        match self {
            Effect::Seq(steps)
            | Effect::Modes(steps)
            | Effect::InTurn(steps)
            | Effect::NextUnusedOption(steps)
            | Effect::RandomUnusedOption(steps)
            | Effect::RandomOptions(_, _, steps) => steps.iter().collect(),
            Effect::IfElse(_, then, otherwise) => vec![then, otherwise],
            Effect::If(_, inner)
            | Effect::Afterwards(inner)
            | Effect::OncePerTurn(inner)
            | Effect::Repeat(_, inner)
            | Effect::RepeatX(_, inner)
            | Effect::PayFaith { then: inner, .. }
            | Effect::Necromancy { then: inner, .. }
            | Effect::EarthRite { then: inner, .. }
            | Effect::PayPp { then: inner, .. }
            | Effect::DiscardRandomHandMatching { then: inner, .. }
            | Effect::ConsumeSigil {
                then: Some(inner), ..
            } => vec![inner],
            // 入れ子を持たない効果。新しい効果を足したらここでコンパイルが止まる。
            Effect::Damage(..)
            | Effect::SplitDamage(..)
            | Effect::Buff(..)
            | Effect::BuffX(..)
            | Effect::SwapStats(..)
            | Effect::Grant(..)
            | Effect::Heal(..)
            | Effect::HealToFull(..)
            | Effect::Summon(..)
            | Effect::SummonForOpponent(..)
            | Effect::AddToHand(..)
            | Effect::Draw(..)
            | Effect::DrawFiltered(..)
            | Effect::RaiseMaxPp(..)
            | Effect::RecoverPp(..)
            | Effect::EvolveTargets(..)
            | Effect::Destroy(..)
            | Effect::Banish(..)
            | Effect::BanishCheapestHandCard
            | Effect::Discard(..)
            | Effect::DiscardHand
            | Effect::ReturnToHand(..)
            | Effect::PutFromHand(..)
            | Effect::PutOnBoard(..)
            | Effect::HandToDeck(..)
            | Effect::CopyHandLeft(..)
            | Effect::CopyEnemyHand(..)
            | Effect::CopyEnemyDeck(..)
            | Effect::SummonFromDeck { .. }
            | Effect::BuffUntilEndOfTurn(..)
            | Effect::GrantUntilEndOfTurn(..)
            | Effect::GrantUntilOpponentTurnEnd(..)
            | Effect::Lose(..)
            | Effect::LoseAbilities(..)
            | Effect::Transform(..)
            | Effect::RaiseEnemyLeaderDamageTaken(..)
            | Effect::AddCountdown(..)
            | Effect::AddCountdownTo(..)
            | Effect::SetCost(..)
            | Effect::ModifyCost(..)
            | Effect::ModifyCostUntilEndOfTurn(..)
            | Effect::SetCostUntilEndOfTurn(..)
            | Effect::HalveDeckCosts
            | Effect::GrantText(..)
            | Effect::LoseLastWords(..)
            | Effect::GainCrest { .. }
            | Effect::AddCrestCountdown(..)
            | Effect::BanishAllCrests
            | Effect::AddCombo(..)
            | Effect::TransformInHand(..)
            | Effect::GrantFaith(..)
            | Effect::SetOwnLeaderMaxLife(..)
            | Effect::ShieldOwnLeaderUntilOpponentTurnEnd
            | Effect::AddGaugeToHand(..)
            | Effect::AddDestroyedCopies { .. }
            | Effect::Remember(..)
            | Effect::RandomHandToDeck(..)
            | Effect::HandAllToDeck
            | Effect::AddToDeck(..)
            | Effect::SummonOneOf { .. }
            | Effect::SummonDestroyedAmulets { .. }
            | Effect::Reanimate(..)
            | Effect::AddCemetery(..)
            | Effect::RecoverEp(..)
            | Effect::StealCopy(..)
            | Effect::SummonDeadCard
            | Effect::DestroyOwnCrest(..)
            | Effect::Spellboost(..)
            | Effect::AddEarthSigils { .. }
            | Effect::ConsumeSigil { then: None, .. }
            | Effect::DrawForOpponent(..)
            | Effect::LowerEnemyLeaderMaxLife(..)
            | Effect::DoubleStats(..)
            | Effect::TransformAllToDeckFollower
            | Effect::SplitFaith
            | Effect::DestroyRandomEnemyFollowers(..)
            | Effect::BuffDeckFollowers(..)
            | Effect::DrawFilteredDistinct(..)
            | Effect::CopyChosenToBoard(..)
            | Effect::AddChosenCardToHand(..)
            | Effect::ModifyCostUntilOpponentTurnEnd(..)
            | Effect::AddAllCrestCountdown(..)
            | Effect::SetStats { .. }
            | Effect::CopyToBoard(..)
            | Effect::CopyBanishedToBoard
            | Effect::SetEnemyLeaderMaxLife(..)
            | Effect::ModifyDeckCosts { .. }
            | Effect::DedupeDeck
            | Effect::GrantLeaderBarrier
            | Effect::DirectSummon
            | Effect::DamageRandom { .. }
            | Effect::RecoverSep(..)
            | Effect::BanishDeck(..)
            | Effect::SummonDestroyedFollowers { .. }
            | Effect::AddDestroyedHighestCostToDeck
            | Effect::TransformHandAndDeck { .. }
            | Effect::TransformChosenToEnemyDeckCopy(..)
            | Effect::ActivateOwnFanfare
            | Effect::ReplaceDeck(..)
            | Effect::WinOnDeckOut
            | Effect::DiscardHandExcept(..)
            | Effect::DiscardHandMatching(..)
            | Effect::HalveEnemyLeaderMaxLife => Vec::new(),
        }
    }

    /// プレイした時点で決める条件（`Cond::DeckHighlanderAtPlay`）。
    pub fn at_play_conds(&self) -> Vec<&Cond> {
        self.settled_conds()
            .into_iter()
            .filter(|c| matches!(c, Cond::DeckHighlanderAtPlay))
            .collect()
    }

    fn collect_settled<'a>(&'a self, out: &mut Vec<Settled<'a>>) {
        match self {
            Effect::Seq(steps)
            | Effect::Modes(steps)
            | Effect::InTurn(steps)
            | Effect::NextUnusedOption(steps)
            | Effect::RandomUnusedOption(steps)
            | Effect::RandomOptions(_, _, steps) => {
                for step in steps {
                    step.collect_settled(out);
                }
            }
            Effect::If(c, inner) => {
                if !c.reads_resolution() {
                    out.push(Settled::Cond(c));
                }
                inner.collect_settled(out);
            }
            // 両方の支流を決める：文面の条件は成り立っても成り立たなくても読まれる（支流は互いに排他なので、もう一度見られるのは高々1つ）。
            Effect::IfElse(c, then, otherwise) => {
                if !c.reads_resolution() {
                    out.push(Settled::Cond(c));
                }
                then.collect_settled(out);
                otherwise.collect_settled(out);
            }
            Effect::Afterwards(_) => {}
            Effect::Repeat(_, inner) | Effect::OncePerTurn(inner) => inner.collect_settled(out),
            // ターン終了時の「信仰値を-nして」も、押した時点で払えるかが決まる [rule:turn-end.faith-pay-settled]。
            Effect::PayFaith { cost, then } => {
                out.push(Settled::FaithPay {
                    node: self,
                    cost: *cost,
                });
                then.collect_settled(out);
            }
            Effect::Necromancy { then, .. } | Effect::PayPp { then, .. } => {
                then.collect_settled(out);
            }
            Effect::EarthRite { then, .. } => then.collect_settled(out),
            Effect::ConsumeSigil {
                then: Some(then), ..
            } => then.collect_settled(out),
            Effect::RepeatX(v, inner) => {
                v.settled(out);
                inner.collect_settled(out);
            }
            Effect::Damage(_, v) | Effect::SplitDamage(_, v) | Effect::Heal(_, v) => v.settled(out),
            Effect::Summon(_, v)
            | Effect::SummonForOpponent(_, v)
            | Effect::AddToHand(_, v)
            | Effect::Draw(v)
            | Effect::RecoverPp(v)
            | Effect::CopyToBoard(_, v) => v.settled(out),
            Effect::CopyBanishedToBoard => {}
            Effect::DestroyRandomEnemyFollowers(v)
            | Effect::AddCountdown(v)
            | Effect::AddAllCrestCountdown(v) => v.settled(out),
            Effect::SetStats { atk, life, .. } => {
                for v in [atk, life].into_iter().flatten() {
                    v.settled(out);
                }
            }
            Effect::Spellboost(_, v) => v.settled(out),
            Effect::ModifyDeckCosts { filter, .. } => {
                if let Some(v) = &filter.cost {
                    v.settled(out);
                }
            }
            Effect::PutOnBoard(_, filter) => {
                if let Some(v) = &filter.cost {
                    v.settled(out);
                }
            }
            Effect::DiscardHandMatching(filter) => {
                if let Some(v) = &filter.cost {
                    v.settled(out);
                }
            }
            Effect::DiscardRandomHandMatching { filter, then } => {
                if let Some(v) = &filter.cost {
                    v.settled(out);
                }
                then.collect_settled(out);
            }
            Effect::BuffX(_, a, b) => {
                a.settled(out);
                b.settled(out);
            }
            Effect::Buff(..)
            | Effect::SwapStats(_)
            | Effect::Grant(..)
            | Effect::HealToFull(_)
            | Effect::DrawFiltered(..)
            | Effect::RaiseMaxPp(_)
            | Effect::EvolveTargets(..)
            | Effect::Destroy(_)
            | Effect::Banish(_)
            | Effect::BanishCheapestHandCard
            | Effect::Discard(_)
            | Effect::DiscardHand
            | Effect::ReturnToHand(_)
            | Effect::PutFromHand(_)
            | Effect::HandToDeck(_)
            | Effect::CopyHandLeft(_)
            | Effect::CopyEnemyHand(_)
            | Effect::CopyEnemyDeck(_)
            | Effect::SummonFromDeck { .. }
            | Effect::BuffUntilEndOfTurn(..)
            | Effect::GrantUntilEndOfTurn(..)
            | Effect::GrantUntilOpponentTurnEnd(..)
            | Effect::Lose(..)
            | Effect::LoseAbilities(_)
            | Effect::Transform(..)
            | Effect::RaiseEnemyLeaderDamageTaken(_)
            | Effect::AddCountdownTo(..)
            | Effect::SetCost(..)
            | Effect::ModifyCost(..)
            | Effect::ModifyCostUntilEndOfTurn(..)
            | Effect::ModifyCostUntilOpponentTurnEnd(..)
            | Effect::SetCostUntilEndOfTurn(..)
            | Effect::HalveDeckCosts
            | Effect::GrantText(..)
            | Effect::LoseLastWords(_)
            | Effect::GainCrest { .. }
            | Effect::AddCrestCountdown(..)
            | Effect::BanishAllCrests
            | Effect::AddCombo(_)
            | Effect::TransformInHand(_)
            | Effect::GrantFaith(_)
            | Effect::SetOwnLeaderMaxLife(_)
            | Effect::ShieldOwnLeaderUntilOpponentTurnEnd
            | Effect::AddGaugeToHand(_)
            | Effect::AddDestroyedCopies { .. }
            | Effect::Remember(_)
            | Effect::RandomHandToDeck(_)
            | Effect::HandAllToDeck
            | Effect::AddToDeck(..)
            | Effect::SummonOneOf { .. }
            | Effect::SummonDestroyedAmulets { .. }
            | Effect::Reanimate(_)
            | Effect::AddCemetery(_)
            | Effect::RecoverEp(_)
            | Effect::StealCopy(_)
            | Effect::SummonDeadCard
            | Effect::DestroyOwnCrest(_)
            | Effect::AddEarthSigils { .. }
            | Effect::ConsumeSigil { then: None, .. }
            | Effect::DrawForOpponent(_)
            | Effect::LowerEnemyLeaderMaxLife(_)
            | Effect::DoubleStats(_)
            | Effect::TransformAllToDeckFollower
            | Effect::BuffDeckFollowers(_, _)
            | Effect::DrawFilteredDistinct(_, _)
            | Effect::CopyChosenToBoard(_)
            | Effect::AddChosenCardToHand(_)
            | Effect::SetEnemyLeaderMaxLife(_)
            | Effect::DedupeDeck
            | Effect::GrantLeaderBarrier
            | Effect::DirectSummon
            | Effect::DamageRandom { .. }
            | Effect::RecoverSep(_)
            | Effect::BanishDeck(_)
            | Effect::SummonDestroyedFollowers { .. }
            | Effect::AddDestroyedHighestCostToDeck
            | Effect::TransformHandAndDeck { .. }
            | Effect::TransformChosenToEnemyDeckCopy(_)
            | Effect::ActivateOwnFanfare
            | Effect::ReplaceDeck(_)
            | Effect::WinOnDeckOut
            | Effect::DiscardHandExcept(_)
            | Effect::HalveEnemyLeaderMaxLife
            | Effect::SplitFaith => {}
        }
    }
}

/// 能力が働く場所。
/// `Faith`・`Granted` の能力をカードに書くのは、`Effect::GrantFaith(n)`・`Effect::GrantText(_, n)` が番号で指せるようにするためだけ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AbilityHome {
    /// カード自身の能力。働く領域とタイミングはトリガーに従う。
    #[default]
    Card,
    /// 【信仰】の雛形。リーダーエリアの信仰からのみ働く（`Game::queue_stage`）。
    Faith,
    /// 他のカードに与えるテキストの雛形：`Effect::GrantText` で与えた先のカードの能力としてだけ働く（`Unit::granted_abilities`、`ReserveState::granted`）。
    /// `Trigger::Granted…` の能力は `Ability::new` がこの場所にする。
    Granted,
}

/// カードが持つ能力。働くタイミング、選択の枠、効果。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ability {
    pub trigger: Trigger,
    pub choices: Vec<ChoiceSpec>,
    pub effect: Effect,
    /// 能力が働く場所（`AbilityHome`）。
    /// 番号（`CardDef::abilities` の添え字）は、どの場所でも `Effect::GrantFaith`・`Effect::GrantText` と `Held` のビットが指す。
    pub home: AbilityHome,
}

impl Ability {
    /// カード自身の能力を作る。
    /// 他のカードに与えるテキストのトリガー（`Trigger::Granted…`）なら、与えた先のカードの能力としてだけ働く `Granted` にする。
    pub fn new(trigger: Trigger, effect: Effect) -> Self {
        let home = if trigger.is_granted_text() {
            AbilityHome::Granted
        } else {
            AbilityHome::Card
        };
        Self::at(trigger, effect, home)
    }

    /// 「自分の信仰は「…」を持つ」：このカードが与える【信仰】の能力。
    /// カード自身からは働かず、リーダーエリアの信仰からだけ働く（`Effect::GrantFaith`）。
    pub fn faith(trigger: Trigger, effect: Effect) -> Self {
        Self::at(trigger, effect, AbilityHome::Faith)
    }

    pub fn at(trigger: Trigger, effect: Effect, home: AbilityHome) -> Self {
        Self {
            trigger,
            choices: Vec::new(),
            effect,
            home,
        }
    }

    #[must_use]
    pub fn choose(mut self, filter: ChoiceFilter, count: impl Into<Value>) -> Self {
        self.choices.push(ChoiceSpec {
            filter,
            count: count.into(),
        });
        self
    }
}
