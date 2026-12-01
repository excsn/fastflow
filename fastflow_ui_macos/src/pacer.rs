//! When the app's next tick is due. Events wake the event loop at any time, so the deadline is
//! kept between wakes rather than set again from each one.

use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct Pacer {
  due: Option<Instant>,
}

impl Pacer {
  /// Call on every wake with how often ticks should come now. Returns whether to tick on this
  /// wake and when to wake next.
  pub fn wake(&mut self, now: Instant, period: Duration) -> (bool, Instant) {
    let tick = self.due.is_none_or(|due| now >= due);
    let next = now + period;
    let due = match self.due {
      Some(due) if !tick => due.min(next),
      _ => next,
    };
    self.due = Some(due);
    (tick, due)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const MS: Duration = Duration::from_millis(1);

  #[test]
  fn the_first_wake_ticks() {
    let t0 = Instant::now();
    assert_eq!(Pacer::default().wake(t0, 50 * MS), (true, t0 + 50 * MS));
  }

  #[test]
  fn wakes_before_the_deadline_do_not_move_it() {
    let t0 = Instant::now();
    let mut p = Pacer::default();
    p.wake(t0, 50 * MS);
    for k in 1..50 {
      assert_eq!(p.wake(t0 + k * MS, 50 * MS), (false, t0 + 50 * MS), "{k}");
    }
  }

  #[test]
  fn a_wake_at_or_past_the_deadline_ticks_and_sets_the_next() {
    let t0 = Instant::now();
    let mut p = Pacer::default();
    p.wake(t0, 50 * MS);
    assert_eq!(p.wake(t0 + 50 * MS, 50 * MS), (true, t0 + 100 * MS));
    assert_eq!(p.wake(t0 + 170 * MS, 50 * MS), (true, t0 + 220 * MS));
  }

  #[test]
  fn a_shorter_period_brings_the_deadline_forward() {
    let t0 = Instant::now();
    let mut p = Pacer::default();
    p.wake(t0, 1000 * MS);
    assert_eq!(p.wake(t0 + 10 * MS, 16 * MS), (false, t0 + 26 * MS));
    assert_eq!(p.wake(t0 + 26 * MS, 16 * MS), (true, t0 + 42 * MS));
  }
}
