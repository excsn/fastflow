//! Where the play bar stands in what the player is playing. That is one range or an output's
//! ranges played one after another. Times are seconds of the scrub file.

use std::ops::Range;

/// How far through `windows` the player is, from 0 to 1, while it plays window `i` at `now`.
pub fn progress(windows: &[Range<f64>], i: usize, now: f64) -> f64 {
  let total: f64 = windows.iter().map(len).sum();
  if windows.is_empty() || total <= 0.0 {
    return 0.0;
  }
  let i = i.min(windows.len() - 1);
  let w = &windows[i];
  let done = windows[..i].iter().map(len).sum::<f64>() + (now - w.start).clamp(0.0, len(w));
  (done / total).clamp(0.0, 1.0)
}

/// The window and the time in it that sit at `fraction` of `windows` played in order.
pub fn locate(windows: &[Range<f64>], fraction: f64) -> (usize, f64) {
  let Some(last) = windows.last() else {
    return (0, 0.0);
  };
  let total: f64 = windows.iter().map(len).sum();
  let mut left = fraction.clamp(0.0, 1.0) * total;
  for (i, w) in windows.iter().enumerate() {
    if left < len(w) || i == windows.len() - 1 {
      return (i, w.start + left.min(len(w)));
    }
    left -= len(w);
  }
  (windows.len() - 1, last.end)
}

fn len(w: &Range<f64>) -> f64 {
  (w.end - w.start).max(0.0)
}

#[cfg(test)]
mod tests {
  use super::*;

  const OUTPUT: [Range<f64>; 2] = [10.0..14.0, 2.0..8.0];

  fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
  }

  #[test]
  fn progress_counts_the_windows_already_played() {
    assert!(close(progress(&OUTPUT, 0, 10.0), 0.0));
    assert!(close(progress(&OUTPUT, 0, 12.0), 0.2));
    assert!(close(progress(&OUTPUT, 1, 2.0), 0.4));
    assert!(close(progress(&OUTPUT, 1, 5.0), 0.7));
    assert!(close(progress(&OUTPUT, 1, 8.0), 1.0));
  }

  #[test]
  fn progress_stays_between_zero_and_one() {
    assert!(close(progress(&OUTPUT, 0, 3.0), 0.0));
    assert!(close(progress(&OUTPUT, 1, 30.0), 1.0));
    assert!(close(progress(&OUTPUT, 9, 5.0), 0.7));
    assert!(close(progress(&[], 0, 5.0), 0.0));
    assert!(close(progress(&[4.0..4.0], 0, 4.0), 0.0));
  }

  #[test]
  fn locate_finds_the_window_under_a_fraction() {
    assert_eq!(locate(&OUTPUT, 0.0), (0, 10.0));
    let (i, t) = locate(&OUTPUT, 0.2);
    assert!(i == 0 && close(t, 12.0), "{i} {t}");
    let (i, t) = locate(&OUTPUT, 0.7);
    assert!(i == 1 && close(t, 5.0), "{i} {t}");
    assert_eq!(locate(&OUTPUT, 1.0), (1, 8.0));
  }

  #[test]
  fn locate_at_a_join_starts_the_next_window() {
    assert_eq!(locate(&OUTPUT, 0.4), (1, 2.0));
  }

  #[test]
  fn locate_clamps_outside_the_bar() {
    assert_eq!(locate(&OUTPUT, -0.5), (0, 10.0));
    assert_eq!(locate(&OUTPUT, 1.5), (1, 8.0));
  }

  #[test]
  fn locate_and_progress_agree() {
    for k in 0..=20 {
      let f = k as f64 / 20.0;
      let (i, t) = locate(&OUTPUT, f);
      assert!(close(progress(&OUTPUT, i, t), f), "{f}");
    }
  }
}
