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

/// The window's shape without the keyboard, and the step it is resized by. Whole steps keep the shape
/// exact, so a size the host hands back while the user drags is never rounded again.
const SHAPE: GuiSize = GuiSize {
    width: 12,
    height: 7,
};
/// The keyboard makes the window a step higher, at every size.
const SHAPE_WITH_KEYBOARD: GuiSize = GuiSize {
    width: 12,
    height: 8,
};

fn shape(keyboard: bool) -> GuiSize {
    if keyboard { SHAPE_WITH_KEYBOARD } else { SHAPE }
}

/// 75 %, in steps of [`SHAPE`]: 720 x 420. Hosts may have less room than the screen takes at
/// 100 %, and then cut off a window that does not get smaller.
const MIN_STEPS: u32 = 60;
/// 300 %: 2880 x 1680.
const MAX_STEPS: u32 = 240;

/// The window sizes asd.4op has, in the unit the system's window API uses: physical pixels on X11
/// and Win32, logical ones on Cocoa.
fn size_of_steps(steps: u32, shape: GuiSize) -> GuiSize {
    let steps = steps.clamp(MIN_STEPS, MAX_STEPS);
    GuiSize {
        width: steps * shape.width,
        height: steps * shape.height,
    }
}

/// The size of a window that is `width` pixels wide where nothing is scaled.
fn size_at_scale(width: u32, scale: f64, shape: GuiSize) -> GuiSize {
    let steps = f64::from(width) * scale / f64::from(shape.width);
    size_of_steps(steps.round() as u32, shape)
}

/// The largest size that fits into `size`, or the smallest one there is.
fn size_within(size: GuiSize, shape: GuiSize) -> GuiSize {
    let steps = (size.width / shape.width).min(size.height / shape.height);
    size_of_steps(steps, shape)
}

/// The plugin window as the host drives it. All calls come from the host's main thread.
pub(crate) struct Gui<'a> {
    host: HostMainThreadHandle<'a>,
    size: Cell<GuiSize>,
    /// The shape of the window. It is that of a screen without the keyboard also while the keyboard
    /// is shown, if the host has refused the window more room.
    shape: Cell<GuiSize>,
    /// The shape and the size before the keyboard was shown or hidden, until the host gives the
    /// window another size. A host may agree to a new size and take it back later.
    before: Cell<Option<(GuiSize, GuiSize)>>,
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
            size: Cell::new(size_at_scale(width, 1.0, SHAPE)),
            shape: Cell::new(SHAPE),
            before: Cell::new(None),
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

    fn set_shape(&self, shape: GuiSize) {
        self.shape.set(shape);
        if let Some(host) = self.host.get_extension::<HostGui>() {
            host.resize_hints_changed(&self.host);
        }
    }

    /// The shape of the window at a size that the host gives it.
    fn shape_at(&self, size: GuiSize) -> GuiSize {
        match self.before.get() {
            Some((shape, before)) if before == size => shape,
            _ => self.shape.get(),
        }
    }

    /// Makes the window as much higher as the keyboard is, or lower again. If the host refuses,
    /// it stays as it is, and the screen fits itself into it.
    fn make_room(&self, keyboard: bool) -> Result<(), PluginError> {
        let (old_shape, old_size) = (self.shape.get(), self.size.get());
        let shape = shape(keyboard);
        if shape == old_shape {
            return Ok(());
        }
        // Set first, because a host may call `set_size` while it is asked to resize.
        self.size
            .set(size_of_steps(old_size.width / shape.width, shape));
        self.before.set(Some((old_shape, old_size)));
        self.set_shape(shape);
        let resized = self
            .request_resize(self.size.get())
            .and_then(|()| self.resize(self.size.get()));
        if resized.is_err() {
            self.size.set(old_size);
            self.before.set(None);
            self.set_shape(old_shape);
        }
        resized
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
    /// Does what the user has done to the keyboard since the last time: gives the window another
    /// size, and wakes a host that has stopped playing.
    pub(crate) fn follow_keyboard(&self) {
        let keyboard = &self.shared.params.keyboard;
        if let Some(shown) = keyboard.take_asked_room() {
            // Refused, the screen makes the room itself.
            let _ = self.gui.make_room(shown);
        }
        if keyboard.needs_waking() {
            self.gui.host.shared().request_process();
        }
    }

    fn close_window(&self) {
        // Taken out first: closing can run system callbacks, and the cell must be free by then.
        let window = self.gui.window.take();
        drop(window);
        // No one is left to let go of a held control.
        self.shared.params.values.end_all_edits();
        self.shared.params.keyboard.close();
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
        let Settings {
            width, keyboard, ..
        } = self.shared.settings.load();
        // What was asked of the last window, which is closed.
        self.shared.params.keyboard.take_asked_room();
        self.gui.shape.set(shape(keyboard));
        self.gui.before.set(None);
        self.gui.width.set(width);
        self.gui.saved_width.set(width);
        // The host may ask for the size before it gives a scale, and some never give one.
        let scale = system_scale();
        self.gui.scale.set(scale);
        let size = size_at_scale(width, scale, self.gui.shape.get());
        self.gui.size.set(size);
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
        self.report_texts();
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
        let size = size_at_scale(self.gui.width.get(), scale, self.gui.shape.get());
        self.gui.before.set(None);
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
        let shape = self.gui.shape.get();
        Some(GuiResizeHints {
            can_resize_horizontally: true,
            can_resize_vertically: true,
            strategy: AspectRatioStrategy::Preserve {
                width: shape.width,
                height: shape.height,
            },
        })
    }

    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        Some(size_within(size, self.gui.shape_at(size)))
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        // Not every host asks `adjust_size` first.
        let shape = self.gui.shape_at(size);
        if shape != self.gui.shape.get() {
            self.gui.set_shape(shape);
        }
        self.gui.before.set(None);
        let size = size_within(size, shape);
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
