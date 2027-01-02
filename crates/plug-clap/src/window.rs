//! The plugin's window as the host drives it, and what goes along with any window.

use crate::flush_timer::FlushTimer;
use crate::main_thread::MainThread;
use crate::plugin::Plugin;
use clack_extensions::gui;
use clack_extensions::gui::{GuiConfiguration, GuiResizeHints, GuiSize, PluginGuiImpl};
use clack_plugin::prelude::{HostMainThreadHandle, PluginError};

/// A window that a plugin brings along. For as long as there can be one, the host is asked about thirty
/// times a second to hear what its user has done.
///
/// `create` is only called for a kind that is supported, and after `destroy`. When `destroy` is through,
/// every control has to be let go of.
pub trait Window: PluginGuiImpl {
    /// Called by the timer on the main thread, from `create` to `destroy`.
    fn tick(&self);
}

/// Makes the window's part on the main thread when the plugin is loaded. Nothing opens yet.
pub type MakeWindow<P> = for<'a> fn(&'a P, HostMainThreadHandle<'a>) -> Box<dyn Window + 'a>;

impl<P> MainThread<'_, P> {
    /// Hosts do not ask for the window of a plugin that has none, as they do not see this extension then.
    fn window(&self) -> Result<&dyn Window, PluginError> {
        let window = self.window.as_deref();
        window.ok_or(PluginError::Message("There is no window"))
    }
}

impl<P: Plugin> PluginGuiImpl for MainThread<'_, P> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        self.window()
            .is_ok_and(|window| window.is_api_supported(configuration))
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        self.window().ok()?.get_preferred_api()
    }

    fn create(&self, configuration: GuiConfiguration) -> Result<(), PluginError> {
        if !self.is_api_supported(configuration) {
            return Err(PluginError::Message("Unsupported window type"));
        }
        self.destroy();
        self.window()?.create(configuration)?;
        self.flush_timer.replace(FlushTimer::start(self.host));
        Ok(())
    }

    fn destroy(&self) {
        if let Ok(window) = self.window() {
            window.destroy();
        }
        drop(self.flush_timer.take());
        // The timer can no longer ask for what is left, or tell of it.
        self.request_flush_of_edits();
        self.tell_changes();
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        self.window()?.set_scale(scale)
    }

    fn get_size(&self) -> Option<GuiSize> {
        self.window().ok()?.get_size()
    }

    fn can_resize(&self) -> bool {
        self.window().is_ok_and(|window| window.can_resize())
    }

    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        self.window().ok()?.get_resize_hints()
    }

    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        self.window().ok()?.adjust_size(size)
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        self.window()?.set_size(size)
    }

    fn set_parent(&self, parent: gui::Window) -> Result<(), PluginError> {
        self.window()?.set_parent(parent)
    }

    fn set_transient(&self, other: gui::Window) -> Result<(), PluginError> {
        self.window()?.set_transient(other)
    }

    fn suggest_title(&self, title: &str) {
        if let Ok(window) = self.window() {
            window.suggest_title(title);
        }
    }

    fn show(&self) -> Result<(), PluginError> {
        self.window()?.show()
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.window()?.hide()
    }
}
