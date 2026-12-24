//! The CLAP `gui` extension: which windows asd.4op supports, how large they are, and when the
//! embedded window opens and closes.

use crate::SynthMain;
use crate::flush_timer::FlushTimer;
use crate::live_screen::LiveScreen;
use crate::settings::Settings;
use crate::window::{ScreenWindow, system_scale};
use baseview::dpi::NativeSize;
use clack_extensions::gui::*;
use clack_plugin::prelude::*;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// The window's shape, and the step it is resized by. Whole steps keep the shape exact, so a
/// size the host hands back while the user drags is never rounded again.
const SHAPE: GuiSize = GuiSize {
    width: 12,
    height: 7,
};
/// 75 %, in steps of [`SHAPE`]: 720 x 420. Hosts may have less room than the screen takes at
/// 100 %, and then cut off a window that does not get smaller.
const MIN_STEPS: u32 = 60;
/// 300 %: 2880 x 1680.
const MAX_STEPS: u32 = 240;

/// The window sizes asd.4op has, in the unit the system's window API uses: physical pixels on X11
/// and Win32, logical ones on Cocoa.
fn size_of_steps(steps: u32) -> GuiSize {
    let steps = steps.clamp(MIN_STEPS, MAX_STEPS);
    GuiSize {
        width: steps * SHAPE.width,
        height: steps * SHAPE.height,
    }
}

/// The size of a window that is `width` pixels wide where nothing is scaled.
fn size_at_scale(width: u32, scale: f64) -> GuiSize {
    size_of_steps((f64::from(width) * scale / f64::from(SHAPE.width)).round() as u32)
}

/// The largest size that fits into `size`, or the smallest one there is.
fn size_within(size: GuiSize) -> GuiSize {
    size_of_steps((size.width / SHAPE.width).min(size.height / SHAPE.height))
}

/// The plugin window as the host drives it. All calls come from the host's main thread.
pub(crate) struct Gui<'a> {
    host: HostMainThreadHandle<'a>,
    size: Cell<GuiSize>,
    scale: Cell<f64>,
    /// The width the user has chosen, as it would be at scale 1. This is what is remembered,
    /// not the size in pixels: so the window looks equally large on a screen with another
    /// scale, and it does not matter how late the host gives the scale.
    width: Cell<u32>,
    /// The width in the settings.
    saved_width: Cell<u32>,
    /// Open from the moment the host provides a parent until it destroys the window. Dropping
    /// it closes the window, so a host that destroys the plugin first leaves nothing behind.
    window: RefCell<Option<ScreenWindow>>,
    /// Runs from `create` to `destroy`, so for as long as there can be a window.
    flush_timer: RefCell<Option<FlushTimer<'a>>>,
}

impl<'a> Gui<'a> {
    pub(crate) fn new(host: HostMainThreadHandle<'a>) -> Self {
        let Settings { width, .. } = Settings::default();
        Self {
            host,
            size: Cell::new(size_at_scale(width, 1.0)),
            scale: Cell::new(1.0),
            width: Cell::new(width),
            saved_width: Cell::new(width),
            window: RefCell::new(None),
            flush_timer: RefCell::new(None),
        }
    }

    pub(crate) fn host(&self) -> &HostMainThreadHandle<'a> {
        &self.host
    }

    fn resize(&self, size: GuiSize) -> Result<(), PluginError> {
        if let Some(window) = &*self.window.borrow() {
            window.resize(native(size))?;
        }
        self.size.set(size);
        Ok(())
    }

    /// Asks the host to give the window's parent another size.
    fn request_resize(&self, size: GuiSize) -> Result<(), PluginError> {
        self.host
            .get_extension::<HostGui>()
            .ok_or(PluginError::Message("The host cannot resize the window"))?
            .request_resize(&self.host, size.width, size.height)?;
        Ok(())
    }

    fn with_window(
        &self,
        action: impl FnOnce(&baseview::Window) -> Result<(), baseview::Error>,
    ) -> Result<(), PluginError> {
        match &*self.window.borrow() {
            Some(window) => Ok(action(window)?),
            None => Err(PluginError::Message("The window has no parent yet")),
        }
    }
}

fn native(size: GuiSize) -> NativeSize<u32> {
    NativeSize::new(size.width, size.height)
}

fn supported_api() -> Option<GuiApiType<'static>> {
    GuiApiType::default_for_current_platform()
}

impl SynthMain<'_> {
    fn close_window(&self) {
        // Taken out first: closing can run system callbacks, and the cell must be free by then.
        let window = self.gui.window.take();
        drop(window);
        // No one is left to let go of a held control.
        self.shared.params.end_all_edits();
    }
}

impl PluginGuiImpl for SynthMain<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        !configuration.is_floating && Some(configuration.api_type) == supported_api()
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration {
            api_type: supported_api()?,
            is_floating: false,
        })
    }

    /// Settles the size and starts the timer. The window itself opens in `set_parent`, inside its parent.
    fn create(&self, configuration: GuiConfiguration) -> Result<(), PluginError> {
        if !self.is_api_supported(configuration) {
            return Err(PluginError::Message("Unsupported window type"));
        }
        self.destroy();
        let Settings { width, .. } = self.shared.settings.load();
        self.gui.width.set(width);
        self.gui.saved_width.set(width);
        // The host may ask for the size before it gives a scale, and some never give one.
        let scale = system_scale();
        self.gui.scale.set(scale);
        self.gui.size.set(size_at_scale(width, scale));
        self.gui
            .flush_timer
            .replace(FlushTimer::start(self.gui.host));
        Ok(())
    }

    fn destroy(&self) {
        self.close_window();
        drop(self.gui.flush_timer.take());
        // The timer can no longer ask for what is left, or tell of it.
        self.request_flush_of_edits();
        self.report_drawing();
        // Only now, and not at every step while the user drags the window larger.
        let width = self.gui.width.get();
        if self.gui.saved_width.replace(width) != width {
            self.shared.settings.save_width(width);
        }
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        if NativeSize::<u32>::IS_LOGICAL {
            return Err(PluginError::Message("The system scales this window itself"));
        }
        if !scale.is_finite() || scale <= 0.0 {
            return Err(PluginError::Message("The scale is not a positive number"));
        }
        let size = size_at_scale(self.gui.width.get(), scale);
        let is_open = self.gui.window.borrow().is_some();
        // Set first, because a host may call `set_size` while it is asked to resize.
        let old = (self.gui.scale.replace(scale), self.gui.size.replace(size));
        // The host sized the parent for the old scale, so that has to follow.
        let resized = if is_open && size != old.1 {
            self.gui.request_resize(size)
        } else {
            Ok(())
        };
        let resized = resized.and_then(|()| self.gui.resize(size));
        if resized.is_err() {
            self.gui.scale.set(old.0);
            self.gui.size.set(old.1);
        }
        resized
    }

    fn get_size(&self) -> Option<GuiSize> {
        Some(self.gui.size.get())
    }

    fn can_resize(&self) -> bool {
        true
    }

    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        Some(GuiResizeHints {
            can_resize_horizontally: true,
            can_resize_vertically: true,
            strategy: AspectRatioStrategy::Preserve {
                width: SHAPE.width,
                height: SHAPE.height,
            },
        })
    }

    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        Some(size_within(size))
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        // Not every host asks `adjust_size` first.
        let size = size_within(size);
        let is_new = size != self.gui.size.get();
        self.gui.resize(size)?;
        // Hosts also confirm the size asd.4op has asked for. That is no choice of the user, and at
        // a limit it would hide how large the window is meant to be.
        if is_new {
            let width = f64::from(size.width) / self.gui.scale.get();
            self.gui.width.set(width.round() as u32);
        }
        Ok(())
    }

    fn set_parent(&self, parent: Window) -> Result<(), PluginError> {
        // baseview panics on a parent it cannot use.
        if Some(parent.api_type()) != supported_api() || parent.as_generic_ptr().is_null() {
            return Err(PluginError::Message("Unusable parent window"));
        }
        self.close_window();
        let params = Arc::clone(&self.shared.params);
        let settings = self.shared.settings.clone();
        let presets = self.shared.presets.clone();
        let opener = self.shared.opener.clone();
        let size = native(self.gui.size.get());
        let window = ScreenWindow::open(&parent, size, move || {
            LiveScreen::new(params, settings, presets).opening_with(opener)
        })?;
        self.gui.window.replace(Some(window));
        Ok(())
    }

    fn set_transient(&self, _window: Window) -> Result<(), PluginError> {
        Err(PluginError::Message("Floating windows are not supported"))
    }

    fn show(&self) -> Result<(), PluginError> {
        self.gui.with_window(baseview::Window::show)
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.gui.with_window(baseview::Window::hide)
    }
}
