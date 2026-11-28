//! One still of a window through ScreenCaptureKit's screenshot call, which arrived in macOS 14.

use std::ptr::NonNull;
use std::sync::Mutex;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
  CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
  kCGColorSpaceSRGB,
};
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
  SCCaptureResolutionType, SCContentFilter, SCScreenshotManager, SCStreamConfiguration, SCWindow,
};

use crate::sck::{error_text, shareable_content, wait};
use crate::{CaptureError, Result};

/// Premultiplied RGBA8, rows packed with no padding, at the window's pixel size.
pub struct Still {
  pub width: u32,
  pub height: u32,
  pub data: Vec<u8>,
}

struct Image(CFRetained<CGImage>);
// SAFETY: a CGImage is immutable once made.
unsafe impl Send for Image {}

/// The largest on-screen window of the app whose name or bundle identifier is `app`, at its pixel size. `shadow`
/// keeps the window's shadow around it.
pub fn window_still(app: &str, shadow: bool) -> Result<Still> {
  if !objc2::available!(macos = 14.0) {
    return Err(CaptureError::BackendMissing(
      "a window still needs macOS 14 or later".into(),
    ));
  }
  let window = largest_window(app)?;
  // SAFETY: a filter over a window ScreenCaptureKit just listed.
  let filter =
    unsafe { SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window) };
  let scale = unsafe { filter.pointPixelScale() } as f64;
  let rect = unsafe { filter.contentRect() };
  let config = unsafe { SCStreamConfiguration::new() };
  unsafe {
    config.setWidth((rect.size.width * scale).round() as usize);
    config.setHeight((rect.size.height * scale).round() as usize);
    config.setShowsCursor(false);
    config.setIgnoreShadowsSingleWindow(!shadow);
    config.setCaptureResolution(SCCaptureResolutionType::Best);
    config.setColorSpaceName(kCGColorSpaceSRGB);
  }
  let image = wait(|tx| {
    let tx = Mutex::new(tx);
    let block = RcBlock::new(move |image: *mut CGImage, err: *mut NSError| {
      let r = match NonNull::new(image) {
        // SAFETY: the image the completion handler delivers is valid for its duration; retaining keeps it.
        Some(image) => Ok(Image(unsafe { CFRetained::retain(image) })),
        None => Err(error_text(err).unwrap_or_else(|| "no image".into())),
      };
      let _ = tx.lock().unwrap().send(r);
    });
    unsafe {
      SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
        &filter,
        &config,
        Some(&block),
      )
    };
  })?
  .map_err(|e| CaptureError::Exited(format!("ScreenCaptureKit: {e}")))?;
  pixels(&image.0)
}

fn largest_window(app: &str) -> Result<Retained<SCWindow>> {
  let content = shareable_content()?;
  let mut best: Option<(f64, Retained<SCWindow>)> = None;
  for window in unsafe { content.windows() }.iter() {
    let Some(owner) = (unsafe { window.owningApplication() }) else {
      continue;
    };
    let named = unsafe { owner.applicationName() }.to_string() == app
      || unsafe { owner.bundleIdentifier() }.to_string() == app;
    if !named || !unsafe { window.isOnScreen() } || unsafe { window.windowLayer() } != 0 {
      continue;
    }
    let frame = unsafe { window.frame() };
    let area = frame.size.width * frame.size.height;
    if best.as_ref().is_none_or(|(most, _)| area > *most) {
      best = Some((area, window));
    }
  }
  best
    .map(|(_, window)| window)
    .ok_or_else(|| CaptureError::Exited(format!("{app} has no window on screen")))
}

/// Draws `image` into premultiplied RGBA in sRGB.
fn pixels(image: &CGImage) -> Result<Still> {
  let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
  let mut data = vec![0u8; width * height * 4];
  let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
    .ok_or_else(|| CaptureError::Exited("no sRGB color space".into()))?;
  let info = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
  {
    // SAFETY: `data` holds `height` rows of `width * 4` bytes and outlives the context, which is dropped first.
    let context = unsafe {
      CGBitmapContextCreate(
        data.as_mut_ptr().cast(),
        width,
        height,
        8,
        width * 4,
        Some(&space),
        info,
      )
    }
    .ok_or_else(|| CaptureError::Exited("no bitmap context".into()))?;
    let rect = CGRect::new(
      CGPoint::new(0.0, 0.0),
      CGSize::new(width as f64, height as f64),
    );
    CGContext::draw_image(Some(&context), rect, Some(image));
  }
  Ok(Still {
    width: width as u32,
    height: height as u32,
    data,
  })
}
