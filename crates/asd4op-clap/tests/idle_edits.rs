//! Edits made on asd.4op's screen while the host processes no audio: how the host learns that it
//! has to ask for them. Nothing here needs a display.

mod support;

use asd4op_clap::live_screen::LiveScreen;
use asd4op_clap::params::{PARAMS, Params};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::{Shape, wave};
use asd4op_ui::{Button, Input, Modifiers, Point, Vec2};
use clack_extensions::gui::{GuiApiType, GuiConfiguration, PluginGui};
use clack_extensions::params::{
    HostParams, HostParamsImplMainThread, HostParamsImplShared, ParamClearFlags, ParamRescanFlags,
    PluginParams,
};
use clack_extensions::state::{HostState as HostStateExtension, HostStateImpl};
use clack_extensions::timer::{HostTimer, HostTimerImpl, PluginTimer, TimerId};
use clack_host::prelude::*;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A's level: 0..=1.
const LEVEL: usize = 3;

#[derive(Clone, Copy, PartialEq)]
enum Timers {
    Offered,
    /// The host has the extension, but gives out no timer.
    Refused,
    Missing,
}

struct HostState {
    timers: Timers,
    running: Mutex<BTreeSet<u32>>,
    created: AtomicUsize,
    flush_requests: AtomicUsize,
    /// How often the plugin said that its state changed.
    marked_dirty: AtomicUsize,
}

struct Shared(Arc<HostState>);
struct Main(Arc<HostState>);
struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = Main;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, shared: &Shared) {
        builder.register::<HostParams>();
        builder.register::<HostStateExtension>();
        if shared.0.timers != Timers::Missing {
            builder.register::<HostTimer>();
        }
    }
}

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}

impl HostParamsImplShared for Shared {
    fn request_flush(&self) {
        self.0.flush_requests.fetch_add(1, Ordering::Relaxed);
    }
}

impl MainThreadHandler<'_> for Main {}

impl HostParamsImplMainThread for Main {
    fn rescan(&self, _flags: ParamRescanFlags) {}
    fn clear(&self, _param_id: ClapId, _flags: ParamClearFlags) {}
}

impl HostStateImpl for Main {
    fn mark_dirty(&self) {
        self.0.marked_dirty.fetch_add(1, Ordering::Relaxed);
    }
}

impl HostTimerImpl for Main {
    fn register_timer(&self, period_ms: u32) -> Result<TimerId, HostError> {
        if self.0.timers == Timers::Refused {
            return Err(HostError::Message("No timers left"));
        }
        assert!((10..=100).contains(&period_ms), "{period_ms} ms");
        let id = self.0.created.fetch_add(1, Ordering::Relaxed) as u32;
        self.0.running.lock().unwrap().insert(id);
        Ok(TimerId(id))
    }

    fn unregister_timer(&self, timer_id: TimerId) -> Result<(), HostError> {
        let known = self.0.running.lock().unwrap().remove(&timer_id.0);
        assert!(known, "unregistered a timer that does not run");
        Ok(())
    }
}

struct Rig {
    plugin: PluginInstance<Handlers>,
    screen: Arc<Params>,
    host: Arc<HostState>,
}

impl Rig {
    fn new(timers: Timers) -> Self {
        let host = Arc::new(HostState {
            timers,
            running: Mutex::default(),
            created: AtomicUsize::new(0),
            flush_requests: AtomicUsize::new(0),
            marked_dirty: AtomicUsize::new(0),
        });
        let (plugin, screen) = support::load::<Handlers>(
            PARAMS,
            |_| Shared(Arc::clone(&host)),
            |shared| Main(Arc::clone(&shared.0)),
        );
        Self {
            plugin,
            screen,
            host,
        }
    }

    fn open_window(&mut self) {
        let handle = self.plugin.plugin_handle();
        let gui = handle.get_extension::<PluginGui>().unwrap();
        let api_type = GuiApiType::default_for_current_platform().unwrap();
        gui.create(
            &handle,
            GuiConfiguration {
                api_type,
                is_floating: false,
            },
        )
        .unwrap();
    }

    fn close_window(&mut self) {
        let handle = self.plugin.plugin_handle();
        handle
            .get_extension::<PluginGui>()
            .unwrap()
            .destroy(&handle);
    }

    fn running_timers(&self) -> Vec<u32> {
        self.host.running.lock().unwrap().iter().copied().collect()
    }

    /// Every running timer ticks once; how often the plugin asked for a flush meanwhile.
    fn tick(&mut self) -> usize {
        self.flush_requests();
        for id in self.running_timers() {
            let handle = self.plugin.plugin_handle();
            let timer = handle.get_extension::<PluginTimer>().unwrap();
            timer.on_timer(&handle, TimerId(id));
        }
        self.flush_requests()
    }

    /// How often the plugin asked for a flush since the last call.
    fn flush_requests(&self) -> usize {
        self.host.flush_requests.swap(0, Ordering::Relaxed)
    }

    /// The flush the plugin asked for; how many events it sent.
    fn flush(&mut self) -> usize {
        let params: PluginParams = self.plugin.plugin_handle().get_extension().unwrap();
        let mut sent = EventBuffer::new();
        params.flush(
            &mut self.plugin.inactive_plugin_handle().unwrap(),
            &InputEvents::empty(),
            &mut sent.as_output(),
        );
        sent.len() as usize
    }
}

#[test]
fn a_timer_runs_while_the_window_exists() {
    let mut rig = Rig::new(Timers::Offered);
    assert!(rig.running_timers().is_empty());
    rig.open_window();
    assert_eq!(rig.running_timers().len(), 1);
    rig.open_window(); // without closing it first
    assert_eq!(rig.running_timers().len(), 1);
    rig.close_window();
    assert!(rig.running_timers().is_empty());
    rig.close_window();
}

#[test]
fn the_timer_asks_for_a_flush_until_the_host_has_every_edit() {
    let mut rig = Rig::new(Timers::Offered);
    rig.open_window();
    assert_eq!(rig.tick(), 0, "nothing to send");

    let screen = Arc::clone(&rig.screen);
    std::thread::spawn(move || {
        screen.begin_edit(LEVEL);
        screen.edit(LEVEL, 0.5);
    })
    .join()
    .unwrap();
    assert_eq!(rig.flush_requests(), 0, "not from the window's thread");
    assert_eq!(rig.tick(), 1);
    assert_eq!(rig.tick(), 1, "the host has not flushed yet");
    assert_eq!(rig.flush(), 2);
    assert_eq!(rig.tick(), 0, "held, but the host knows");

    rig.screen.end_edit(LEVEL);
    assert_eq!(rig.tick(), 1);
    assert_eq!(rig.flush(), 1);
    assert_eq!(rig.tick(), 0);

    // Clicked without a change of value, between two ticks.
    rig.screen.begin_edit(LEVEL);
    rig.screen.end_edit(LEVEL);
    assert_eq!(rig.tick(), 1);
    assert_eq!(rig.flush(), 2);
    assert_eq!(rig.tick(), 0);
}

#[test]
fn closing_the_window_ends_a_drag_and_asks_for_a_last_flush() {
    for timers in [Timers::Offered, Timers::Refused, Timers::Missing] {
        let mut rig = Rig::new(timers);
        rig.open_window();
        rig.screen.begin_edit(LEVEL);
        rig.screen.edit(LEVEL, 0.5);
        assert_eq!(rig.flush(), 2);
        rig.flush_requests();
        rig.close_window();
        assert_eq!(rig.flush_requests(), 1);
        assert_eq!(rig.flush(), 1, "the end of the gesture");
        rig.close_window();
        assert_eq!(rig.flush_requests(), 0);
    }
}

#[test]
fn without_a_timer_edits_wait_for_the_host_but_are_never_lost() {
    for timers in [Timers::Refused, Timers::Missing] {
        let mut rig = Rig::new(timers);
        rig.open_window();
        rig.screen.begin_edit(LEVEL);
        rig.screen.edit(LEVEL, 0.5);
        rig.screen.end_edit(LEVEL);
        assert_eq!(rig.tick(), 0);
        let handle = rig.plugin.plugin_handle();
        let params = handle.get_extension::<PluginParams>().unwrap();
        let value = params.get_value(&handle, ClapId::new(LEVEL as u32));
        assert_eq!(value, Some(0.5), "the host reads the edit all the same");
        assert_eq!(rig.flush(), 3);
    }
}

#[test]
fn a_plugin_destroyed_with_its_window_leaves_no_timer_behind() {
    let mut rig = Rig::new(Timers::Offered);
    rig.open_window();
    let Rig { plugin, host, .. } = rig;
    drop(plugin);
    assert!(host.running.lock().unwrap().is_empty());
}

impl Rig {
    /// How often the plugin said that its state changed since the last call.
    fn marked_dirty(&self) -> usize {
        self.host.marked_dirty.swap(0, Ordering::Relaxed)
    }

    /// A screen on operator A's drawn wave, as the window has it.
    fn screen_on_drawn_wave(&self) -> LiveScreen {
        let params = Arc::clone(&self.screen);
        let mut screen = LiveScreen::new(params, SettingsFile::none(), PresetFolder::none());
        screen.resize(960, 560);
        for at in [WAVE_TAB, PENCIL] {
            click(&mut screen, at);
        }
        screen
    }
}

const WAVE_TAB: Point = Point::new(424.0, 80.0);
const PENCIL: Point = Point::new(900.0, 80.0);
/// Operator A's first bars, at 64 partials, at half their height.
const BAR_1: Point = Point::new(312.0, 194.0);
const BAR_20: Point = Point::new(500.0, 194.0);

fn press(screen: &mut LiveScreen, at: Point) {
    screen.handle(Input::Press {
        at,
        button: Button::Left,
        modifiers: Modifiers::default(),
        time: Instant::now(),
    });
}

fn release(screen: &mut LiveScreen) {
    screen.handle(Input::Release {
        button: Button::Left,
    });
}

fn click(screen: &mut LiveScreen, at: Point) {
    press(screen, at);
    release(screen);
}

#[test]
fn a_whole_drag_over_the_bars_is_one_change_of_the_state() {
    let mut rig = Rig::new(Timers::Offered);
    rig.open_window();
    let mut screen = rig.screen_on_drawn_wave();
    rig.tick();
    assert_eq!(rig.marked_dirty(), 0, "nothing drawn yet");

    press(&mut screen, BAR_1);
    for step in 1..=20 {
        let at = BAR_1 + Vec2::new(f64::from(step) * 9.4, f64::from(step % 3) * 20.0);
        screen.handle(Input::Move {
            at,
            modifiers: Modifiers::default(),
        });
        rig.tick();
    }
    assert_eq!(rig.marked_dirty(), 0, "not while the drag goes on");
    release(&mut screen);
    let drawn = rig.screen.drawn_waves().levels(0);
    assert_ne!(drawn[..20], wave::sine_levels()[..20]);
    rig.tick();
    assert_eq!(rig.marked_dirty(), 1);
    rig.tick();
    assert_eq!(rig.marked_dirty(), 0);

    // A click is one too, but a click that changes nothing is none.
    click(&mut screen, BAR_20);
    click(&mut screen, BAR_20 + Vec2::new(0.0, -30.0));
    rig.tick();
    assert_eq!(rig.marked_dirty(), 1, "both before the tick");
    // Long enough after it not to be a double-click, which would type instead.
    std::thread::sleep(std::time::Duration::from_millis(500));
    click(&mut screen, BAR_20 + Vec2::new(0.0, -30.0));
    rig.tick();
    assert_eq!(rig.marked_dirty(), 0);
}

#[test]
fn a_drawing_finished_as_the_window_closes_still_changes_the_state() {
    for timers in [Timers::Offered, Timers::Refused, Timers::Missing] {
        let mut rig = Rig::new(timers);
        rig.open_window();
        let mut screen = rig.screen_on_drawn_wave();
        press(&mut screen, BAR_1);
        // The window closes during the drag, which ends it.
        screen.handle(Input::FocusLost);
        rig.close_window();
        assert_eq!(rig.marked_dirty(), 1);
    }
}

#[test]
fn a_copied_drawn_wave_is_one_change_of_the_state() {
    let mut rig = Rig::new(Timers::Offered);
    rig.open_window();
    rig.screen
        .drawn_waves()
        .set_levels(1, &wave::starting_levels(Shape::Saw));
    let params = Arc::clone(&rig.screen);
    let mut screen = LiveScreen::new(params, SettingsFile::none(), PresetFolder::none());
    screen.resize(960, 560);
    let modifiers = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let (b, c) = (Point::new(76.0, 190.0), Point::new(146.0, 190.0));
    for changes in [1, 0] {
        screen.handle(Input::Press {
            at: b,
            button: Button::Left,
            modifiers,
            time: Instant::now(),
        });
        screen.handle(Input::Move { at: c, modifiers });
        release(&mut screen);
        rig.tick();
        // The second time the wave is there already.
        assert_eq!(rig.marked_dirty(), changes);
    }
    let [b, c] = [1, 2].map(|x| rig.screen.drawn_waves().levels(x));
    assert_eq!(b, c);
}
