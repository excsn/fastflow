pub mod compositor;
pub mod crop;
pub mod export;
pub mod ffmpeg;
pub mod focus;
pub mod job;
pub mod overlay;
pub mod shot;
pub mod synthetic;

use std::fmt;

use fastflow_core::cancel::Cancel;
use fastflow_core::recording::SegmentInfo;

/// RGBA8, rows packed with no padding.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
  pub width: u32,
  pub height: u32,
  pub data: Vec<u8>,
}

impl Frame {
  pub fn black(width: u32, height: u32) -> Frame {
    let mut data = vec![0; (width * height * 4) as usize];
    data
      .as_chunks_mut::<4>()
      .0
      .iter_mut()
      .for_each(|px| px[3] = 255);
    Frame {
      width,
      height,
      data,
    }
  }
}

#[derive(Debug)]
pub enum RenderError {
  Io(std::io::Error),
  Decode(String),
  Encode(String),
  Cancelled,
}

impl fmt::Display for RenderError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      RenderError::Io(e) => write!(f, "render i/o: {e}"),
      RenderError::Decode(why) => write!(f, "decode: {why}"),
      RenderError::Encode(why) => write!(f, "encode: {why}"),
      RenderError::Cancelled => write!(f, "cancelled"),
    }
  }
}

impl std::error::Error for RenderError {}

impl From<std::io::Error> for RenderError {
  fn from(e: std::io::Error) -> Self {
    RenderError::Io(e)
  }
}

pub type Result<T> = std::result::Result<T, RenderError>;

pub trait FrameSource {
  /// Surface size and scale for the segment playing at `src_t`.
  fn segment_at(&self, src_t: f64) -> &SegmentInfo;
  fn fps(&self) -> f64;
  /// The latest frame at or before `src_t`. Decodes forward only; `src_t` must not decrease.
  fn advance_to(&mut self, src_t: f64) -> Result<&Frame>;
  /// Restarts decoding at `src_t`. Called at most once per slice, never per frame.
  fn seek(&mut self, src_t: f64) -> Result<()>;
}

pub trait FrameSink {
  fn write(&mut self, frame: &Frame) -> Result<()>;
  fn finish(self: Box<Self>) -> Result<()>;
}

/// Passes frames on to `inner` until `cancel` is set, then refuses the next one.
pub struct CancelSink {
  inner: Box<dyn FrameSink>,
  cancel: Cancel,
}

impl CancelSink {
  pub fn new(inner: Box<dyn FrameSink>, cancel: Cancel) -> CancelSink {
    CancelSink { inner, cancel }
  }
}

impl FrameSink for CancelSink {
  fn write(&mut self, frame: &Frame) -> Result<()> {
    if self.cancel.is_cancelled() {
      return Err(RenderError::Cancelled);
    }
    self.inner.write(frame)
  }

  fn finish(self: Box<Self>) -> Result<()> {
    self.inner.finish()
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::compositor::{self, Framing, RenderSettings};
  use crate::synthetic::{RecordingSink, SyntheticSource};
  use fastflow_core::cancel::Cancel;
  use fastflow_core::config::PacingConfig;
  use fastflow_core::timeline::Timeline;

  #[test]
  fn a_cancelled_render_stops_at_the_next_frame() {
    let timeline = Timeline::build(&[1.0], 4.0, &PacingConfig::default());
    let mut src = SyntheticSource::new((8, 4), 30.0, 120);
    let cancel = Cancel::new();
    let mut sink = CancelSink::new(Box::new(RecordingSink::default()), cancel.clone());
    let mut written = 0;
    let result = compositor::render(
      &mut src,
      &mut sink,
      &timeline,
      Framing::Prefitted,
      None,
      RenderSettings {
        size: (8, 4),
        fps: 30,
      },
      &mut |done, _| {
        written = done;
        if done == 3 {
          cancel.clone().cancel();
        }
      },
    );
    assert!(matches!(result, Err(RenderError::Cancelled)), "{result:?}");
    assert_eq!(written, 3);
    assert_eq!(RenderError::Cancelled.to_string(), "cancelled");
  }
}
