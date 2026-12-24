//! What the host reads and types for the values of an old and of a new sound, how it learns that the
//! texts have changed, and that it reaches every limit. Nothing here needs a display.

mod support;

use asd4op_clap::live_screen::LiveScreen;
use asd4op_clap::params::{ALGORITHM, GAIN, LFO_FADE_IN, OP_BASE, PARAMS, Params};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::Rules;
use asd4op_ui::{Button, Input, Modifiers, Point};
use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags,
    PluginParams,
};
use clack_extensions::state::PluginState;
use clack_extensions::timer::{HostTimer, HostTimerImpl, PluginTimer, TimerId};
use clack_host::events::event_types::ParamValueEvent;
use clack_host::prelude::*;
use std::ffi::CString;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Saved by asd.4op 0.1.0.
const OLD: &[u8] = include_bytes!("fixtures/volume-routes.state");
const COARSE: usize = OP_BASE[0];
const ATTACK: usize = OP_BASE[0] + 3;

/// What the plugin asked the host to look at again.
type Rescans = Arc<Mutex<Vec<ParamRescanFlags>>>;

struct Shared(Rescans);
struct Main(Rescans);
struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = Main;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Shared) {
        builder.register::<HostParams>().register::<HostTimer>();
    }
}

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

impl HostParamsImplShared for Shared {
    fn request_flush(&self) {}
}

impl MainThreadHandler<'_> for Main {}

impl HostParamsImplMainThread for Main {
    fn rescan(&self, flags: ParamRescanFlags) {
        self.0.lock().unwrap().push(flags);
    }

    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

impl HostTimerImpl for Main {
    fn register_timer(&self, _period_ms: u32) -> Result<TimerId, HostError> {
        Ok(TimerId(1))
    }

    fn unregister_timer(&self, _timer_id: TimerId) -> Result<(), HostError> {
        Ok(())
    }
}

struct Host {
    plugin: PluginInstance<Handlers>,
    /// As the window has them.
    params: Arc<Params>,
    rescans: Rescans,
}

impl Host {
    fn new() -> Self {
        let rescans = Rescans::default();
        let (plugin, params) = support::load::<Handlers>(
            PARAMS,
            |_| Shared(Arc::clone(&rescans)),
            |shared| Main(Arc::clone(&shared.0)),
        );
        Self {
            plugin,
            params,
            rescans,
        }
    }

    fn load(&mut self, mut project: &[u8]) {
        let handle = self.plugin.plugin_handle();
        let state: PluginState = handle.get_extension().unwrap();
        state.load(&handle, &mut project).unwrap();
    }

    fn save(&mut self) -> Vec<u8> {
        let handle = self.plugin.plugin_handle();
        let state: PluginState = handle.get_extension().unwrap();
        let mut project = Vec::new();
        state.save(&handle, &mut project).unwrap();
        project
    }

    fn text(&mut self, id: usize, value: f64) -> String {
        let handle = self.plugin.plugin_handle();
        let params: PluginParams = handle.get_extension().unwrap();
        let mut buffer = [0; 32];
        let text = params.value_to_text(&handle, ClapId::new(id as u32), value, &mut buffer);
        String::from_utf8(text.unwrap().to_vec()).unwrap()
    }

    /// The text of the value that a typed one stands for.
    fn typed(&mut self, id: usize, text: &str) -> String {
        let handle = self.plugin.plugin_handle();
        let params: PluginParams = handle.get_extension().unwrap();
        let typed = CString::new(text).unwrap();
        let value = params.text_to_value(&handle, ClapId::new(id as u32), &typed);
        self.text(id, value.unwrap())
    }

    fn value(&mut self, id: usize) -> f64 {
        let handle = self.plugin.plugin_handle();
        let params: PluginParams = handle.get_extension().unwrap();
        params.get_value(&handle, ClapId::new(id as u32)).unwrap()
    }

    fn automate(&mut self, id: usize, value: f64) {
        let params: PluginParams = self.plugin.plugin_handle().get_extension().unwrap();
        let mut events = EventBuffer::new();
        let id = ClapId::new(id as u32);
        events.push(&ParamValueEvent::new(0, id, Pckn::match_all(), value));
        params.flush(
            &mut self.plugin.inactive_plugin_handle().unwrap(),
            &events.as_input(),
            &mut OutputEvents::void(),
        );
    }

    fn rescans(&self) -> Vec<ParamRescanFlags> {
        std::mem::take(&mut self.rescans.lock().unwrap())
    }

    fn open_window(&mut self) {
        let handle = self.plugin.plugin_handle();
        let gui: PluginGui = handle.get_extension().unwrap();
        let configuration = GuiConfiguration {
            api_type: GuiApiType::default_for_current_platform().unwrap(),
            is_floating: false,
        };
        gui.create(&handle, configuration).unwrap();
    }

    fn close_window(&mut self) {
        let handle = self.plugin.plugin_handle();
        let gui: PluginGui = handle.get_extension().unwrap();
        gui.destroy(&handle);
    }

    fn tick(&mut self) {
        let handle = self.plugin.plugin_handle();
        let timer: PluginTimer = handle.get_extension().unwrap();
        timer.on_timer(&handle, TimerId(1));
    }
}

#[test]
fn the_host_reads_and_types_times_by_the_rules_of_the_sound() {
    let mut host = Host::new();
    let new = host.save();
    for (project, longest) in [(OLD, "20.00 s"), (&new, "60.00 s")] {
        host.load(project);
        for id in [ATTACK, LFO_FADE_IN] {
            assert_eq!(host.text(id, 1.0), longest);
            assert_eq!(host.text(id, 0.1), "2.0 ms");
            assert_eq!(host.typed(id, "12 s"), "12.00 s");
            assert_eq!(host.typed(id, "90 s"), longest);
        }
    }
}

const ALL_AGAIN: ParamRescanFlags = ParamRescanFlags::VALUES.union(ParamRescanFlags::TEXT);

#[test]
fn a_project_with_other_rules_gives_the_same_values_other_texts() {
    let mut host = Host::new();
    let new = host.save();
    for (project, told) in [
        (OLD, ALL_AGAIN),
        (OLD, ParamRescanFlags::VALUES),
        (&new, ALL_AGAIN),
        (&new, ParamRescanFlags::VALUES),
    ] {
        host.load(project);
        assert_eq!(host.rescans(), [told]);
    }
}

#[test]
fn a_preset_with_other_rules_does_too() {
    let folder = std::env::temp_dir().join(format!("asd4op-host-texts-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let old = Params::default();
    old.load(OLD).unwrap();
    fs::write(folder.join("a.4op"), old.save()).unwrap();
    fs::write(folder.join("b.4op"), old.save()).unwrap();
    fs::write(folder.join("c.4op"), Params::default().save()).unwrap();

    let mut host = Host::new();
    host.open_window();
    let mut screen = LiveScreen::new(
        Arc::clone(&host.params),
        SettingsFile::none(),
        PresetFolder::at(&folder),
    );
    screen.resize(960, 560);
    let mut next = || {
        screen.handle(Input::Press {
            at: Point::new(489.0, 30.0),
            button: Button::Left,
            modifiers: Modifiers::default(),
            time: Instant::now(),
        });
        screen.handle(Input::Release {
            button: Button::Left,
        });
    };
    for (rules, told) in [
        (Rules::FIRST, vec![ALL_AGAIN]),
        (Rules::FIRST, vec![]),
        (Rules::NEWEST, vec![ALL_AGAIN]),
    ] {
        next();
        assert_eq!(host.params.rules(), rules);
        assert_eq!(host.rescans(), [], "not from the window's thread");
        host.tick();
        assert_eq!(host.rescans(), told);
        host.tick();
        assert_eq!(host.rescans(), [], "once is enough");
    }
    // The timer is gone with the window.
    next();
    host.close_window();
    assert_eq!(host.rescans(), [ALL_AGAIN]);
    fs::remove_dir_all(&folder).unwrap();
}

/// In an old sound too, whose times alone end where they did.
#[test]
fn every_limit_can_be_automated_and_is_there_after_saving_and_loading() {
    for (project, longest) in [(Some(OLD), "20.00 s"), (None, "60.00 s")] {
        let limits = [
            (COARSE, 48.0, "x48"),
            (ALGORITHM, 12.0, "12"),
            (GAIN, 6.0, "6.0 dB"),
            (ATTACK, 1.0, longest),
            (LFO_FADE_IN, 1.0, longest),
        ];
        let mut host = Host::new();
        project.into_iter().for_each(|project| host.load(project));
        for (id, value, _) in limits {
            // More than it can be is the most.
            host.automate(id, value + 1.0);
        }
        let mut other = Host::new();
        other.load(&host.save());
        for host in [&mut host, &mut other] {
            for (id, value, text) in limits {
                assert_eq!(host.value(id), value);
                assert_eq!(host.text(id, value), text);
            }
            let patch = host.params.patch();
            assert_eq!((patch.ops[0].ratio, patch.algorithm), (48.0, 12));
            assert!((patch.gain - 1.9953).abs() < 1e-4);
            let seconds = if project.is_some() { 20.0 } else { 60.0 };
            assert_eq!(
                (patch.ops[0].env.attack_s, patch.lfo.fade_in_s),
                (seconds, seconds)
            );
        }
    }
}
