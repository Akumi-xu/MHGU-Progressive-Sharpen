//! Ground sharpening. The demo's pre-heal array selects a rate by speed,
//! not a sequence of three different strokes. GU owns the finish at frame 260.
const STONE: u32 = 56;
const ALCHEMY: u32 = 252;
const FISH: u32 = 362;
const SUPPLY: u32 = 1720;
const PRE_HEAL: [u32; 3] = [20, 30, 60];
const FRAMES: [f32; 4] = [100.0, 144.0, 192.0, 238.0];

pub fn restore_amount(delta: u32, current: u32, maximum: u32) -> u32 {
    delta.min(maximum.saturating_sub(current))
}

pub struct Session {
    pub item: u32,
    pub count: u32,
    pub total: u32,
    pub cost: Option<u32>,
    pub completed: u32,
    pub issued: u32,
    seen: u32,
    per_stroke: u32,
    finished: bool,
}

impl Session {
    // GU 1.4.0 +0x19BE78 returns 4 after clearing a depleted stack.
    // Cache that success just like a normal decrement. 5 is no stock.
    pub fn record_cost(&mut self, result: u32) -> bool {
        if !matches!(result, 0..=2 | 4) || !self.needs_cost() {
            return false;
        }
        self.cost = Some(result);
        true
    }

    // Native mode is the result of the meal roll, including Slow Sharpening.
    // Zero means no override. Use GU's existing jumps instead of advancing time.
    pub fn begin(item: u32, mode: u32, fast: bool, slow: bool, short: bool) -> Option<Self> {
        let total = match item {
            STONE | FISH => 150,
            ALCHEMY | SUPPLY => 100,
            _ => return None,
        };
        if mode > 4 {
            return None;
        }
        let limit = 3 - u32::from(item == FISH) - u32::from(short) + u32::from(slow);
        let count = if fast {
            1
        } else if mode == 0 {
            limit
        } else {
            mode.min(limit)
        };
        // The fourth stroke is a GU penalty. Keep the pre-finish budget at 60.
        let per_stroke = if count == 4 {
            60 / 4
        } else {
            PRE_HEAL[(3 - count) as usize]
        };
        Some(Self {
            item,
            count,
            total,
            cost: None,
            completed: 0,
            issued: 0,
            seen: 0,
            per_stroke,
            finished: false,
        })
    }

    // Native 1/2/3-stroke routes jump from 96/142/190 to the last contact.
    // Only scheduled contacts count. A repeated sample, rewind, or denied
    // contact cannot re-issue a stroke at the next tick.
    pub fn observe(&mut self, frame: f32) -> u32 {
        if self.finished || !frame.is_finite() {
            return 0;
        }
        let previous = self.seen;
        while self.seen < self.count {
            let threshold = if self.seen + 1 == self.count {
                FRAMES[3]
            } else {
                FRAMES[self.seen as usize]
            };
            if frame < threshold {
                break;
            }
            self.seen += 1;
        }
        self.seen - previous
    }

    pub fn commit(&mut self) -> u32 {
        if self.finished || self.cost.is_none() || self.completed >= self.seen {
            return 0;
        }
        self.completed += 1;
        self.issued += self.per_stroke;
        self.per_stroke
    }

    pub fn finish(&self, current: u32, maximum: u32) -> u32 {
        restore_amount(self.total.saturating_sub(self.issued), current, maximum)
    }

    pub fn needs_cost(&self) -> bool {
        !self.finished && self.cost.is_none()
    }

    // A speed change can cross the last contact and GU's finish in one
    // update. Native completion runs first. Close the round before sampling
    // the frame again, even if no contacts were observed at all.
    pub fn settle(&mut self, native: u32, current: u32, maximum: u32) -> u32 {
        if self.finished {
            return 0;
        }
        self.finished = true;
        if self.cost.is_some() && native == self.total {
            self.finish(current, maximum)
        } else {
            native
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depleted_stack_still_pays_for_the_first_contact() {
        let mut s = Session::begin(STONE, 0, false, false, false).unwrap();
        assert_eq!(s.observe(100.), 1);
        for result in [3, 5, 6, 7, u32::MAX] {
            assert!(!s.record_cost(result));
            assert_eq!(s.commit(), 0);
        }
        assert!(s.record_cost(4));
        assert!(!s.record_cost(1));
        assert_eq!(s.cost, Some(4));
        assert_eq!(s.commit(), 20);
        assert_eq!(s.finish(70, 350), 130);
    }

    #[test]
    fn ground_rates_and_cost() {
        for (item, fast, slow, amount, frames) in [
            (STONE, false, false, 20, &[100., 144., 238.][..]),
            (FISH, false, false, 30, &[100., 238.][..]),
            (STONE, true, false, 60, &[238.][..]),
            (FISH, true, false, 60, &[238.][..]),
            (STONE, false, true, 15, &FRAMES[..]),
            (FISH, false, true, 20, &[100., 144., 238.][..]),
        ] {
            let mut s = Session::begin(item, 0, fast, slow, false).unwrap();
            assert_eq!(s.count, frames.len() as u32);
            for &frame in frames {
                assert_eq!(s.observe(frame - 0.1), 0);
                assert_eq!(s.observe(frame), 1);
                if s.cost.is_none() {
                    assert_eq!(s.commit(), 0);
                    s.cost = Some(1);
                }
                assert_eq!(s.commit(), amount);
                assert_eq!(s.commit(), 0);
                assert_eq!(s.observe(frame), 0);
            }
            assert_eq!(s.issued, 60);
            assert_eq!(s.finish(110, 350), 90);
            assert_eq!(s.observe(260.), 0);
        }
    }

    #[test]
    fn supports_native_effects_and_shortcuts() {
        for item in [STONE, SUPPLY, ALCHEMY, FISH] {
            for mode in 0..=4 {
                for short in [false, true] {
                    for slow in [false, true] {
                        let mut s = Session::begin(item, mode, false, slow, short).unwrap();
                        assert!((1..=4).contains(&s.count));
                        assert!(mode == 0 || s.count <= mode);
                        assert_eq!(s.observe(239.25), s.count);
                        s.cost = Some(0);
                        for _ in 0..s.count {
                            s.commit();
                        }
                        let total = if matches!(item, STONE | FISH) {
                            150
                        } else {
                            100
                        };
                        assert_eq!(s.issued, 60);
                        assert_eq!(s.finish(110, 350) + s.issued, total);
                    }
                }
            }
        }
        assert_eq!(
            Session::begin(STONE, 0, false, false, true).unwrap().count,
            2
        );
        assert_eq!(
            Session::begin(STONE, 2, false, false, false).unwrap().count,
            2
        );
        assert!(Session::begin(STONE, 5, false, false, false).is_none());
        assert!(Session::begin(16, 0, false, false, false).is_none());
    }

    #[test]
    fn dropped_samples_rewind_and_restart() {
        let mut s = Session::begin(STONE, 0, false, false, false).unwrap();
        for frame in [0., f32::NAN, f32::INFINITY, 99.99] {
            assert_eq!(s.observe(frame), 0);
        }
        assert_eq!(s.observe(145.), 2);
        s.cost = Some(2);
        assert_eq!(s.commit() + s.commit(), 40);
        assert_eq!(s.observe(99.), 0);
        assert_eq!(s.observe(192.), 0);
        assert_eq!(s.observe(238.7), 1);
        assert_eq!(s.commit(), 20);
        assert_eq!(s.observe(238.), 0);
        let s = Session::begin(STONE, 0, false, false, false).unwrap();
        assert!(s.cost.is_none());
        assert_eq!(s.issued, 0);
    }

    #[test]
    fn cap_including_finish_and_failed_contact() {
        let mut s = Session::begin(STONE, 0, false, false, false).unwrap();
        assert_eq!(s.observe(100.), 1); // first contact denied
        assert_eq!(s.observe(101.), 0);
        assert_eq!(s.observe(144.), 1);
        s.cost = Some(1);
        assert_eq!(restore_amount(s.commit(), 340, 350), 10);
        assert_eq!(s.finish(350, 350), 0);
        assert_eq!(s.finish(351, 350), 0);
        assert_eq!(s.finish(70, 350), 130);
        assert_eq!(s.finish(320, 350), 30);
    }

    #[test]
    fn accelerated_finish_cannot_replay_a_stroke_or_charge() {
        for frame in [90., 110., 150., 238.] {
            let mut s = Session::begin(STONE, 0, false, false, false).unwrap();
            let contacts = s.observe(frame);
            if contacts > 0 {
                assert!(s.record_cost(1));
            }
            for _ in 0..contacts {
                s.commit();
            }
            assert_eq!(s.needs_cost(), contacts == 0);
            let applied = s.settle(150, 50 + s.issued, 350);
            assert_eq!(s.issued + applied, 150);
            assert_eq!(s.observe(261.), 0);
            assert!(!s.needs_cost());
            assert!(!s.record_cost(1));
            assert_eq!(s.commit(), 0);
            assert_eq!(s.settle(150, 200, 350), 0);
        }
    }
}
