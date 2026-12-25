//! Screenshots with no display server. GPUI's test platform lays out and paints as on screen, the
//! wgpu renderer draws the frame off screen (on lavapipe where there is no GPU) and reads it back.
//! Text uses the embedded fonts only, so a picture does not depend on the machine's fonts.

use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use gpui::{
    px, size, App, Entity, HeadlessAppContext, PlatformHeadlessRenderer, PlatformInput, Render,
    Window,
};
use gpui_renderer_wgpu::{CosmicTextSystem, WgpuHeadlessRenderer};
use image::{ImageFormat, RgbaImage};

use crate::{set_ui_scale, Assets, FONT_FAMILY};

/// A rendered frame.
pub struct Shot {
    /// One pixel per point of the window at 100 %.
    pub image: RgbaImage,
    /// Time to lay out and paint the view again, on the CPU.
    pub frame: Duration,
    /// Time to draw that frame on the GPU (or lavapipe) and read it back.
    pub render: Duration,
}

impl Shot {
    /// The frame as a PNG file.
    pub fn png(&self) -> Result<Vec<u8>> {
        let mut bytes = Cursor::new(Vec::new());
        self.image.write_to(&mut bytes, ImageFormat::Png)?;
        Ok(bytes.into_inner())
    }

    /// The colour of a pixel as `0xRRGGBB`.
    pub fn pixel(&self, x: u32, y: u32) -> u32 {
        let [r, g, b, _] = self.image.get_pixel(x, y).0;
        u32::from_be_bytes([0, r, g, b])
    }
}

/// An application with no display, in which any number of views can be photographed.
pub struct Harness {
    cx: HeadlessAppContext,
}

impl Harness {
    /// # Errors
    /// If no Vulkan or GL adapter can render, lavapipe included.
    pub fn new() -> Result<Self> {
        // GPUI would only report a missing renderer later, without the reason.
        WgpuHeadlessRenderer::new().context(
            "no adapter to render with: install a Vulkan driver (mesa-vulkan-drivers has lavapipe)",
        )?;
        let text = Arc::new(CosmicTextSystem::new_without_system_fonts(FONT_FAMILY));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), || {
            let renderer = WgpuHeadlessRenderer::new()?;
            Ok(Some(Box::new(renderer) as Box<dyn PlatformHeadlessRenderer>))
        });
        cx.update(crate::init);
        Ok(Self { cx })
    }

    /// The application the views run in, for measurements that drive a window themselves.
    pub fn context(&mut self) -> &mut HeadlessAppContext {
        &mut self.cx
    }

    /// Renders the view `build` returns in a window of `width` by `height` pixels, with the
    /// interface at `scale` (1.0 is 100 %).
    ///
    /// # Errors
    /// If the window cannot be opened or the renderer fails.
    pub fn shot<V: Render + 'static>(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> Result<Shot> {
        self.shot_after(width, height, scale, build, Vec::new())
    }

    /// Like [`Harness::shot`], after the window received `input`, a frame between each event,
    /// and a second passed: a picture of a hover, a press, a drag under way or a tooltip.
    ///
    /// # Errors
    /// As [`Harness::shot`].
    pub fn shot_after<V: Render + 'static>(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
        input: Vec<PlatformInput>,
    ) -> Result<Shot> {
        let bounds = size(px(width as f32), px(height as f32));
        let window = self.cx.open_window(bounds, |window, cx| {
            set_ui_scale(window, scale);
            build(window, cx)
        })?;
        let window = window.into();
        // The test window starts at 2 pixels per point.
        self.cx.simulate_window_scale_factor_change(window, 1.0);
        self.cx.run_until_parked();
        let pointed = !input.is_empty();
        for event in input {
            self.cx.update_window(window, |_, window, cx| {
                window.dispatch_event(event, cx);
                window.refresh();
            })?;
            self.cx.run_until_parked();
        }

        if pointed {
            self.cx.advance_clock(Duration::from_secs(1));
            self.cx.run_until_parked();
        }
        // A menu finds its button in one frame and each submenu its parent in the next.
        let mut frame = Duration::ZERO;
        for _ in 0..3 {
            let start = Instant::now();
            self.cx
                .update_window(window, |_, window, _| window.refresh())?;
            self.cx.run_until_parked();
            frame = start.elapsed();
        }

        let start = Instant::now();
        let image = self.cx.capture_screenshot(window)?;
        let render = start.elapsed();

        self.cx
            .update_window(window, |_, window, _| window.remove_window())?;
        self.cx.run_until_parked();
        Ok(Shot {
            image,
            frame,
            render,
        })
    }
}
