pub const THUMB_W: u32 = 160;
pub const THUMB_H: u32 = 90;

pub fn thumb(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (THUMB_W * THUMB_H) as usize];
    if w == 0 || h == 0 {
        return out;
    }
    let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    if rgba.len() < expected {
        return out;
    }

    for ty in 0..THUMB_H {
        let y0 = (u64::from(ty) * u64::from(h) / u64::from(THUMB_H)) as u32;
        let y1 = ((u64::from(ty + 1) * u64::from(h) / u64::from(THUMB_H)) as u32)
            .max(y0 + 1)
            .min(h);
        for tx in 0..THUMB_W {
            let x0 = (u64::from(tx) * u64::from(w) / u64::from(THUMB_W)) as u32;
            let x1 = ((u64::from(tx + 1) * u64::from(w) / u64::from(THUMB_W)) as u32)
                .max(x0 + 1)
                .min(w);

            let mut sum: u64 = 0;
            let mut count: u64 = 0;
            for y in y0..y1 {
                let row_offset = (y as usize) * (w as usize) * 4;
                for x in x0..x1 {
                    let idx = row_offset + (x as usize) * 4;
                    let r = u64::from(rgba[idx]);
                    let g = u64::from(rgba[idx + 1]);
                    let b = u64::from(rgba[idx + 2]);
                    let luma = (77 * r + 150 * g + 29 * b) >> 8;
                    sum += luma;
                    count += 1;
                }
            }
            out[(ty * THUMB_W + tx) as usize] = sum.checked_div(count).unwrap_or(0) as u8;
        }
    }
    out
}

pub fn diff(a: &[u8], b: &[u8]) -> f32 {
    assert_eq!(a.len(), b.len(), "thumbnail slices must have equal length");
    if a.is_empty() {
        return 0.0;
    }
    let sum: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    (sum as f64 / (a.len() as f64 * 255.0)) as f32
}

/// フレームを保存した理由。`index.jsonl` の `reason` 欄に書く語を持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveReason {
    /// 最初のフレーム、または画面が変わって落ち着いた。
    Stable,
    /// 前の保存から `max_gap_ms` 以上たっても保存していない。
    Gap,
}

impl SaveReason {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Gap => "gap",
        }
    }
}

/// 撮ったフレームを読みと保存に回すかを決める、軽い変化の判定。
pub struct ChangeDetector {
    pub change_threshold: f32,
    pub stable_threshold: f32,
    pub stable_frames: u32,
    /// 前の保存からこのミリ秒数がたつと、画面が変わっていれば落ち着いていなくても保存する。0なら間隔による保存をしない。
    pub max_gap_ms: u64,
    saved_ref: Option<Vec<u8>>,
    prev_thumb: Option<Vec<u8>>,
    steady_run: u32,
    last_save_ms: Option<u64>,
}

impl ChangeDetector {
    pub fn new(
        change_threshold: f32,
        stable_threshold: f32,
        stable_frames: u32,
        max_gap_ms: u64,
    ) -> Self {
        Self {
            change_threshold,
            stable_threshold,
            stable_frames,
            max_gap_ms,
            saved_ref: None,
            prev_thumb: None,
            steady_run: 0,
            last_save_ms: None,
        }
    }

    /// 1フレームを渡し、保存すべきならその理由を返す。
    ///
    /// `now_ms` は単調増加する時刻（ミリ秒）。
    /// 間隔の判定にだけ使う。
    /// 間隔の保存は、保存したフレームとの差が `change_threshold` を超えるフレームでだけ起こす。
    /// 止まった画面を一定の間隔で増やさないために、この条件を設ける。
    pub fn push(&mut self, thumb: Vec<u8>, now_ms: u64) -> Option<SaveReason> {
        let Some(ref saved) = self.saved_ref else {
            self.saved_ref = Some(thumb.clone());
            self.prev_thumb = Some(thumb);
            self.steady_run = 0;
            self.last_save_ms = Some(now_ms);
            return Some(SaveReason::Stable);
        };

        if let Some(ref prev) = self.prev_thumb {
            if diff(prev, &thumb) < self.stable_threshold {
                self.steady_run = self.steady_run.saturating_add(1);
            } else {
                self.steady_run = 0;
            }
        }

        let changed = diff(saved, &thumb) > self.change_threshold;
        let settled = self.steady_run >= self.stable_frames;
        self.prev_thumb = Some(thumb.clone());

        // 落ち着いた保存と間隔の保存が同じフレームで条件を満たすなら、落ち着いた保存にする。
        let reason = if changed && settled {
            Some(SaveReason::Stable)
        } else if changed && self.gap_due(now_ms) {
            Some(SaveReason::Gap)
        } else {
            None
        };

        if reason.is_some() {
            self.saved_ref = Some(thumb);
            self.steady_run = 0;
            self.last_save_ms = Some(now_ms);
        }
        reason
    }

    /// 前の保存から `max_gap_ms` 以上たったか。`max_gap_ms` が0なら常に偽。
    fn gap_due(&self, now_ms: u64) -> bool {
        if self.max_gap_ms == 0 {
            return false;
        }
        self.last_save_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= self.max_gap_ms)
    }
}
