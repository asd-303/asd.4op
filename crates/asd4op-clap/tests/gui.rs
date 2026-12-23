//! The plugin window seen from a CLAP host, up to the point where a parent window is needed.
//! Nothing here needs a display: asd.4op opens its window only once the host hands it a parent.

use asd4op_clap::Synth;
use asd4op_clap::params::PARAMS;
use clack_extensions::gui::{
    AspectRatioStrategy, GuiApiType, GuiConfiguration, GuiError, GuiResizeHints, GuiSize, PluginGui,
};
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_host::factory::plugin::PluginFactory;
use clack_host::prelude::*;
use clack_plugin::entry::SinglePluginEntry;

struct Shared;
struct Handlers;

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}
impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

struct Rig {
    plugin: PluginInstance<Handlers>,
    gui: PluginGui,
}

impl Rig {
    fn new() -> Self {
        let info = HostInfo::new("asd4op-test", "", "", "").unwrap();
        let entry = PluginEntry::load_from_clack::<SinglePluginEntry<Synth>>(c"").unwrap();
        let descriptor = entry
            .get_factory::<PluginFactory>()
            .unwrap()
            .plugin_descriptor(0)
            .unwrap();
        let mut plugin = PluginInstance::<Handlers>::new(
            |_| Shared,
            |_| (),
            &entry,
            descriptor.id().unwrap(),
            &info,
        )
        .unwrap();
        let gui = plugin.plugin_handle().get_extension().unwrap();
        Self { plugin, gui }
    }

    /// A plugin whose window was created at 100 %, whatever scale the system running the test has.
    fn created() -> Self {
        let mut rig = Self::new();
        rig.create().unwrap();
        if !native_api().uses_logical_size() {
            rig.set_scale(1.0).unwrap();
        }
        rig
    }

    fn create(&mut self) -> Result<(), GuiError> {
        self.gui
            .create(&self.plugin.plugin_handle(), embedded(native_api()))
    }

    fn set_scale(&mut self, scale: f64) -> Result<(), GuiError> {
        self.gui.set_scale(&self.plugin.plugin_handle(), scale)
    }

    fn size(&mut self) -> (u32, u32) {
        let size = self.gui.get_size(&self.plugin.plugin_handle()).unwrap();
        (size.width, size.height)
    }

    fn set_size(&mut self, width: u32, height: u32) {
        self.gui
            .set_size(&self.plugin.plugin_handle(), GuiSize { width, height })
            .unwrap();
    }

    fn adjust(&mut self, width: u32, height: u32) -> (u32, u32) {
        let size = self
            .gui
            .adjust_size(&self.plugin.plugin_handle(), GuiSize { width, height })
            .unwrap();
        (size.width, size.height)
    }

    fn destroy(&mut self) {
        self.gui.destroy(&self.plugin.plugin_handle());
    }

    fn state_and_values(&mut self) -> (Vec<u8>, Vec<f64>) {
        let handle = self.plugin.plugin_handle();
        let mut blob = Vec::new();
        let state = handle.get_extension::<PluginState>().unwrap();
        state.save(&handle, &mut blob).unwrap();
        let params = handle.get_extension::<PluginParams>().unwrap();
        let values = PARAMS
            .iter()
            .map(|d| {
                let id = ClapId::new(d.id as u32);
                params.get_value(&handle, id).unwrap()
            })
            .collect();
        (blob, values)
    }
}

fn native_api() -> GuiApiType<'static> {
    GuiApiType::default_for_current_platform().unwrap()
}

fn embedded(api_type: GuiApiType) -> GuiConfiguration {
    GuiConfiguration {
        api_type,
        is_floating: false,
    }
}

#[test]
fn only_the_embedded_native_window_is_supported() {
    let mut rig = Rig::new();
    let gui = rig.gui;
    let handle = rig.plugin.plugin_handle();
    for api_type in [
        GuiApiType::X11,
        GuiApiType::WIN32,
        GuiApiType::COCOA,
        GuiApiType::WAYLAND,
        GuiApiType(c"unknown"),
    ] {
        assert_eq!(
            gui.is_api_supported(&handle, embedded(api_type)),
            api_type == native_api(),
            "{api_type:?}"
        );
        let floating = GuiConfiguration {
            api_type,
            is_floating: true,
        };
        assert!(!gui.is_api_supported(&handle, floating), "{api_type:?}");
        assert!(gui.create(&handle, floating).is_err(), "{api_type:?}");
    }
    assert_eq!(gui.get_preferred_api(&handle), Some(embedded(native_api())));
}

#[test]
fn opens_at_the_base_size_times_the_host_scale() {
    let mut rig = Rig::created();
    assert_eq!(rig.size(), (960, 560));
    if native_api().uses_logical_size() {
        return; // The system scales the window itself; there is no host scale to apply.
    }
    for (scale, size) in [
        (1.25, (1200, 700)),
        (1.5, (1440, 840)),
        (2.0, (1920, 1120)),
        (3.0, (2880, 1680)),
    ] {
        rig.set_scale(scale).unwrap();
        assert_eq!(rig.size(), size, "scale {scale}");
    }
}

#[test]
fn a_scale_outside_the_size_limits_opens_at_the_limit() {
    let mut rig = Rig::created();
    if native_api().uses_logical_size() {
        return;
    }
    rig.set_scale(0.5).unwrap();
    assert_eq!(rig.size(), (720, 420));
    rig.set_scale(4.0).unwrap();
    assert_eq!(rig.size(), (2880, 1680));
}

#[test]
fn a_scale_that_is_not_a_positive_number_is_refused() {
    let mut rig = Rig::created();
    rig.set_size(1920, 1120);
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(rig.set_scale(scale).is_err(), "{scale}");
        assert_eq!(rig.size(), (1920, 1120), "{scale}");
    }
}

#[test]
fn the_host_is_told_the_window_resizes_with_a_fixed_shape() {
    let mut rig = Rig::created();
    let handle = rig.plugin.plugin_handle();
    assert!(rig.gui.can_resize(&handle));
    assert_eq!(
        rig.gui.get_resize_hints(&handle),
        Some(GuiResizeHints {
            can_resize_horizontally: true,
            can_resize_vertically: true,
            strategy: AspectRatioStrategy::Preserve {
                width: 12,
                height: 7
            },
        })
    );
}

#[test]
fn resizing_keeps_the_shape_and_never_exceeds_the_request() {
    let mut rig = Rig::created();
    for width in (960..=2880).step_by(37) {
        for height in (560..=1680).step_by(41) {
            let (w, h) = rig.adjust(width, height);
            assert!(w <= width && h <= height, "{width}x{height} -> {w}x{h}");
            assert_eq!(w * 7, h * 12, "{width}x{height} -> {w}x{h}");
            // The larger side that fits: one step up would not.
            assert!(
                w + 12 > width || h + 7 > height,
                "{width}x{height} -> {w}x{h}"
            );
            // Hosts feed the answer back while dragging; it must not creep.
            assert_eq!(rig.adjust(w, h), (w, h));
        }
    }
}

#[test]
fn resizing_stops_at_75_and_300_percent() {
    let mut rig = Rig::created();
    assert_eq!(rig.adjust(0, 0), (720, 420));
    assert_eq!(rig.adjust(719, 5000), (720, 420));
    assert_eq!(rig.adjust(5000, 5000), (2880, 1680));
    assert_eq!(rig.adjust(u32::MAX, u32::MAX), (2880, 1680));
}

#[test]
fn a_size_from_the_host_is_kept_within_shape_and_limits() {
    let mut rig = Rig::created();
    rig.set_size(1920, 1120);
    assert_eq!(rig.size(), (1920, 1120));
    rig.set_size(1920, 5000);
    assert_eq!(rig.size(), (1920, 1120));
    rig.set_size(1, 1);
    assert_eq!(rig.size(), (720, 420));
}

#[test]
fn closing_a_window_that_is_not_open_is_harmless() {
    let mut rig = Rig::new();
    rig.destroy();
    for _ in 0..3 {
        rig.create().unwrap();
        rig.destroy();
        rig.destroy();
    }
    // The host may also drop the plugin without closing its window first.
    rig.create().unwrap();
}

#[test]
fn showing_without_a_parent_window_is_refused() {
    let mut rig = Rig::created();
    let handle = rig.plugin.plugin_handle();
    assert!(rig.gui.show(&handle).is_err());
    assert!(rig.gui.hide(&handle).is_err());
}

#[test]
fn window_calls_change_neither_the_state_nor_the_parameters() {
    let mut rig = Rig::new();
    let before = rig.state_and_values();
    rig.create().unwrap();
    let _ = rig.set_scale(2.0);
    rig.set_size(1200, 700);
    rig.adjust(1000, 1000);
    assert_eq!(rig.state_and_values(), before);
    rig.destroy();
    assert_eq!(rig.state_and_values(), before);
}
