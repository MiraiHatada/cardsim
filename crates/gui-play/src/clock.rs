//! まとめ役（[`Director`]）は時刻を読まないので、画面が経過時間を渡し、次の呼び出しを予約する。
//!
//! 予約は1つだけで、予約し直すと前の予約は効かなくなる。渡す時間は、前に渡した時刻からの差。
//! 対局を動かす操作は [`PlayView::direct`] を通す。操作前の時間を新しい手の後の待ち時間に含めないため。

use std::time::{Duration, Instant};

use cardsim_app::Match;
use cardsim_gui_playback::{Amount, Director, Gap, Policy, Wake};
use gpui_kit::{Context, Window};

use crate::layout::FOLLOW_FRAMES;
use crate::view::PlayView;

/// 対戦画面の再生の方針。演出の量は「なし」に固定し、変えられるのは手と手の間だけ。
fn policy(gap: Gap) -> Policy {
    Policy {
        amount: Amount::None,
        gap,
        ..Policy::default()
    }
}

/// 時計の状態。
#[derive(Debug, Default)]
pub(super) struct Clock {
    /// まとめ役に最後に時間を渡した時刻。
    last: Option<Instant>,
    /// 今の予約の番号。予約し直すたびに進むので、古い予約は何もしない。
    ticket: u64,
    /// 次のフレームで実行する予約の番号。
    frame: Option<u64>,
}

impl PlayView {
    /// `game` を受け持つまとめ役を作る。
    pub(super) fn director_for(&self, game: &Match) -> Director {
        Director::new(
            game,
            game.session().visibility(self.show_hidden),
            policy(self.gap),
            crate::seed_from_time(),
        )
    }

    /// 前に渡した時刻からの差を、まとめ役に渡す。
    fn pass_time(&mut self, cx: &Context<Self>) {
        let now = cx.background_executor().now();
        let elapsed = self
            .clock
            .last
            .replace(now)
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        if let Some((game, director)) = self.game.as_mut().zip(self.director.as_mut()) {
            director.advance(game, elapsed);
        }
    }

    /// 経過時間を渡してから、まとめ役の操作 `f` を通す。対局が無ければ `None`。
    pub(super) fn direct<R>(
        &mut self,
        cx: &Context<Self>,
        f: impl FnOnce(&mut Director, &mut Match) -> R,
    ) -> Option<R> {
        self.pass_time(cx);
        let (game, director) = self.game.as_mut().zip(self.director.as_mut())?;
        Some(f(director, game))
    }

    /// 画面とタブが前にあるかどうかと経過時間をまとめ役に伝え、CPUの思考を開始して次の呼び出しを予約する。
    /// 画面かタブが後ろにある間の時間は数えず、前に戻った時刻から計り直す。
    pub(super) fn keep_playing(&mut self, cx: &mut Context<Self>) {
        let before = self.position();
        let front = self.in_front(cx);
        self.direct(cx, |director, game| director.set_front(game, front));
        if self.position() != before {
            // 持っていたCPUの手が入った。
            self.selection.clear();
            self.follow = FOLLOW_FRAMES;
        }
        self.schedule_agent(cx);
        self.wake_later(cx);
    }

    /// 次に起こす時を1つ予約する。前の予約は効かなくなる。
    fn wake_later(&mut self, cx: &mut Context<Self>) {
        self.clock.ticket += 1;
        self.clock.frame = None;
        let ticket = self.clock.ticket;
        let wake = self
            .game
            .as_ref()
            .zip(self.director.as_ref())
            .map_or(Wake::Idle, |(game, director)| director.wake(game));
        match wake {
            Wake::Idle => {}
            Wake::EveryFrame => {
                self.clock.frame = Some(ticket);
                cx.notify();
            }
            Wake::After(rest) => {
                let timer = cx.background_executor().timer(rest);
                cx.spawn(async move |this, cx| {
                    timer.await;
                    this.update(cx, |this, cx| this.woken(ticket, cx)).ok();
                })
                .detach();
            }
        }
    }

    /// 次のフレームを待つ予約があれば、描画時にコールバックを登録する。
    pub(super) fn request_clock_frame(&mut self, window: &mut Window, cx: &Context<Self>) {
        if let Some(ticket) = self.clock.frame.take() {
            cx.on_next_frame(window, move |this, _, cx| this.woken(ticket, cx));
        }
    }

    /// 予約した時が来た。盤面の位置が変わったときだけ描き直す。
    fn woken(&mut self, ticket: u64, cx: &mut Context<Self>) {
        if ticket != self.clock.ticket {
            return;
        }
        let before = self.position();
        self.pass_time(cx);
        if self.position() == before {
            self.wake_later(cx);
        } else {
            self.selection.clear();
            self.changed(cx);
        }
    }

    fn position(&self) -> (usize, usize) {
        self.game.as_ref().map_or((0, 0), |game| {
            (game.session().len(), game.session().current())
        })
    }
}
