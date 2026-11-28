//! A still of one window: placed on a canvas of a fixed size, such as an App Store screenshot, or written as it is.
//! Frames here hold premultiplied RGBA, which is what a window's shadow and rounded corners resample and blend
//! correctly in.

use std::path::Path;

use fastflow_core::geom::Rect;

use crate::crop::Cropper;
use crate::{Frame, RenderError, Result};

/// The share of the canvas left clear on each side of the window.
pub const MARGIN: f64 = 0.06;

/// Where a `window` of pixels lands on a `canvas`: centered, scaled down to fit inside the margin and never scaled
/// up, since that would only blur it.
pub fn fit(window: (u32, u32), canvas: (u32, u32), margin: f64) -> (u32, u32, u32, u32) {
  let room_w = canvas.0 as f64 * (1.0 - 2.0 * margin);
  let room_h = canvas.1 as f64 * (1.0 - 2.0 * margin);
  let scale = (room_w / window.0 as f64)
    .min(room_h / window.1 as f64)
    .min(1.0);
  let w = ((window.0 as f64 * scale).round() as u32).max(1);
  let h = ((window.1 as f64 * scale).round() as u32).max(1);
  ((canvas.0 - w) / 2, (canvas.1 - h) / 2, w, h)
}

/// `window` on an opaque canvas of `canvas` pixels filled with `background`.
pub fn place(
  window: &Frame,
  canvas: (u32, u32),
  background: [u8; 3],
  margin: f64,
) -> Result<Frame> {
  let (x, y, w, h) = fit((window.width, window.height), canvas, margin);
  let scaled = if (w, h) == (window.width, window.height) {
    window.clone()
  } else {
    let mut dst = Frame::black(w, h);
    Cropper::default().crop_into(
      window,
      Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
      },
      &mut dst,
    )?;
    dst
  };
  let mut out = vec![0u8; (canvas.0 * canvas.1 * 4) as usize];
  for pixel in out.as_chunks_mut::<4>().0 {
    *pixel = [background[0], background[1], background[2], 255];
  }
  for row in 0..h {
    for col in 0..w {
      let s = ((row * w + col) * 4) as usize;
      let d = (((y + row) * canvas.0 + x + col) * 4) as usize;
      let alpha = scaled.data[s + 3] as u32;
      for c in 0..3 {
        let under = out[d + c] as u32 * (255 - alpha) / 255;
        out[d + c] = (scaled.data[s + c] as u32 + under).min(255) as u8;
      }
    }
  }
  Ok(Frame {
    width: canvas.0,
    height: canvas.1,
    data: out,
  })
}

/// `#rrggbb` as its three channels.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
  let hex = text.strip_prefix('#')?;
  if hex.len() != 6 {
    return None;
  }
  let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
  Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Writes `frame` as a PNG: RGB when `opaque`, which the App Store requires, else RGBA with straight alpha.
pub fn write_png(frame: &Frame, path: &Path, opaque: bool) -> Result<()> {
  let file = std::io::BufWriter::new(std::fs::File::create(path)?);
  let mut encoder = png::Encoder::new(file, frame.width, frame.height);
  encoder.set_depth(png::BitDepth::Eight);
  let encode = |e: png::EncodingError| RenderError::Encode(format!("png: {e}"));
  let data: Vec<u8> = if opaque {
    encoder.set_color(png::ColorType::Rgb);
    frame
      .data
      .as_chunks::<4>()
      .0
      .iter()
      .flat_map(|p| [p[0], p[1], p[2]])
      .collect()
  } else {
    encoder.set_color(png::ColorType::Rgba);
    frame
      .data
      .as_chunks::<4>()
      .0
      .iter()
      .flat_map(|&p| unpremultiply(p))
      .collect()
  };
  let mut writer = encoder.write_header().map_err(encode)?;
  writer.write_image_data(&data).map_err(encode)?;
  writer.finish().map_err(encode)
}

fn unpremultiply([r, g, b, a]: [u8; 4]) -> [u8; 4] {
  if a == 0 {
    return [0, 0, 0, 0];
  }
  let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
  [un(r), un(g), un(b), a]
}

#[cfg(test)]
mod tests {
  use super::*;

  fn solid(width: u32, height: u32, pixel: [u8; 4]) -> Frame {
    Frame {
      width,
      height,
      data: pixel.repeat((width * height) as usize),
    }
  }

  #[test]
  fn a_window_is_centered_inside_the_margin_and_never_enlarged() {
    assert_eq!(
      fit((1000, 600), (2880, 1800), MARGIN),
      (940, 600, 1000, 600)
    );
    let (x, y, w, h) = fit((3200, 2000), (2880, 1800), 0.05);
    assert_eq!((w, h), (2592, 1620), "scaled to the room the margin leaves");
    assert_eq!((x, y), (144, 90));
  }

  #[test]
  fn the_canvas_is_opaque_with_the_window_over_the_background() {
    let mut window = solid(4, 2, [200, 100, 50, 255]);
    window.data[0..4].copy_from_slice(&[0, 0, 0, 0]);
    window.data[4..8].copy_from_slice(&[64, 32, 16, 128]);
    let out = place(&window, (20, 10), [10, 20, 30], 0.0).unwrap();
    assert_eq!((out.width, out.height), (20, 10));
    let at = |x: u32, y: u32| &out.data[((y * 20 + x) * 4) as usize..][..4];
    assert_eq!(at(0, 0), [10, 20, 30, 255], "the background");
    assert_eq!(
      at(8, 4),
      [10, 20, 30, 255],
      "a clear corner of the window shows the background"
    );
    assert_eq!(
      at(9, 4),
      [64 + 4, 32 + 9, 16 + 14, 255],
      "a half-clear shadow blends over it"
    );
    assert_eq!(at(10, 4), [200, 100, 50, 255]);
    assert!(out.data.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
  }

  #[test]
  fn a_larger_window_is_scaled_down_onto_the_canvas() {
    let out = place(
      &solid(400, 200, [255, 255, 255, 255]),
      (100, 100),
      [0, 0, 0],
      0.0,
    )
    .unwrap();
    let at = |x: u32, y: u32| out.data[((y * 100 + x) * 4) as usize];
    assert_eq!(
      (at(50, 50), at(50, 10)),
      (255, 0),
      "400×200 fits as 100×50 across the middle"
    );
  }

  #[test]
  fn colors_are_read_as_hex() {
    assert_eq!(parse_color("#1d1d1f"), Some([0x1d, 0x1d, 0x1f]));
    assert_eq!(parse_color("1d1d1f"), None);
    assert_eq!(parse_color("#1d1d1"), None);
  }

  #[test]
  fn an_opaque_still_is_written_without_alpha() {
    let path = std::env::temp_dir().join(format!("fastflow_shot_{}.png", std::process::id()));
    write_png(&solid(3, 2, [1, 2, 3, 255]), &path, true).unwrap();
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let reader = decoder.read_info().unwrap();
    assert_eq!(reader.info().color_type, png::ColorType::Rgb);
    assert_eq!((reader.info().width, reader.info().height), (3, 2));
    std::fs::remove_file(&path).unwrap();
    assert_eq!(unpremultiply([64, 32, 16, 128]), [128, 64, 32, 128]);
  }
}
