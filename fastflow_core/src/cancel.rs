//! A flag one thread sets and a long job polls to stop early.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Clones share one flag.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
  pub fn new() -> Cancel {
    Cancel::default()
  }

  pub fn cancel(&self) {
    self.0.store(true, Ordering::Relaxed);
  }

  pub fn is_cancelled(&self) -> bool {
    self.0.load(Ordering::Relaxed)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_clone_sees_the_cancel() {
    let c = Cancel::new();
    let seen = c.clone();
    assert!(!seen.is_cancelled());
    c.cancel();
    assert!(seen.is_cancelled());
  }
}
