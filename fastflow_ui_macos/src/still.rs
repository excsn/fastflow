//! The `shot` request: a still of another app's window, written as a PNG.

use std::path::Path;

use fastflow_capture::still::window_still;
use fastflow_daemon::protocol::Shot;
use fastflow_render::Frame;
use fastflow_render::shot::{self, MARGIN};

/// The canvas colour when the request names none.
const BACKGROUND: [u8; 3] = [0x1d, 0x1d, 0x1f];

pub fn take(
  app: &str,
  out: &str,
  size: Option<[u32; 2]>,
  background: Option<&str>,
) -> Result<Shot, String> {
  let path = Path::new(out);
  if !path.is_absolute() {
    return Err(format!("{out} is not an absolute path"));
  }
  if size.is_some_and(|[w, h]| w == 0 || h == 0) {
    return Err("a canvas is at least one pixel each way".into());
  }
  let background = match background {
    Some(text) => {
      shot::parse_color(text).ok_or_else(|| format!("{text} is not a #rrggbb colour"))?
    }
    None => BACKGROUND,
  };
  let still = window_still(app, true).map_err(|e| e.to_string())?;
  let window = Frame {
    width: still.width,
    height: still.height,
    data: still.data,
  };
  let (frame, opaque) = match size {
    Some([w, h]) => (
      shot::place(&window, (w, h), background, MARGIN).map_err(|e| e.to_string())?,
      true,
    ),
    None => (window, false),
  };
  shot::write_png(&frame, path, opaque).map_err(|e| e.to_string())?;
  Ok(Shot {
    path: out.to_owned(),
    size: [frame.width, frame.height],
  })
}
