//! The room that the keyboard on the screen takes, asked from the host. Nothing here needs a display:
//! the window has no parent yet, and the screen is the test's own.

mod support;

use asd4op_clap::live_screen::LiveScreen;
use asd4op_clap::params::{PARAMS, Params};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::{Button, Input, Modifiers, Point};
use clack_extensions::gui::{
    AspectRatioStrategy, GuiApiType, GuiConfiguration, GuiSize, HostGui, HostGuiImpl, PluginGui,
};
use clack_extensions::timer::{HostTimer, HostTimerImpl, PluginTimer, TimerId};
use clack_host::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The small keyboard in the strip.
const SIGN: Point = Point::new(823.0, 30.0);
const TIMER: TimerId = TimerId(1);

#[derive(Default)]
struct HostState {
    refuses: AtomicBool,
    asked: Mutex<Vec<(u32, u32)>>,
    process_requests: AtomicUsize,
}

struct Shared(Arc<HostState>);
struct Main;
struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = Main;
    type AudioProcessor<'a> = ();

    fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Shared) {
        builder.register::<HostGui>().register::<HostTimer>();
    }
}

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {
        self.0.process_requests.fetch_add(1, Ordering::Relaxed);
    }
    fn request_callback(&self) {}
}

impl HostGuiImpl for Shared {
    fn resize_hints_changed(&self) {}

    fn request_resize(&self, size: GuiSize) -> Result<(), HostError> {
        self.0.asked.lock().unwrap().push((size.width, size.height));
        if self.0.refuses.load(Ordering::Relaxed) {
            return Err(HostError::Message("The window stays as it is"));
        }
        Ok(())
    }

    fn request_show(&self) -> Result<(), HostError> {
        Ok(())
    }
    fn request_hide(&self) -> Result<(), HostError> {
        Ok(())
    }
    fn closed(&self, _was_destroyed: bool) {}
}

impl MainThreadHandler<'_> for Main {}

impl HostTimerImpl for Main {
    fn register_timer(&self, _period_ms: u32) -> Result<TimerId, HostError> {
        Ok(TIMER)
    }
    fn unregister_timer(&self, _timer_id: TimerId) -> Result<(), HostError> {
        Ok(())
    }
}

struct Rig {
    plugin: PluginInstance<Handlers>,
    gui: PluginGui,
    screen: LiveScreen,
    host: Arc<HostState>,
}

impl Rig {
    /// An open window, 1200 pixels wide.
    fn new() -> Self {
        let host = Arc::<HostState>::default();
        let (mut plugin, params): (_, Arc<Params>) =
            support::load::<Handlers>(PARAMS, |_| Shared(Arc::clone(&host)), |_| Main);
        let handle = plugin.plugin_handle();
        let gui: PluginGui = handle.get_extension().unwrap();
        let configuration = GuiConfiguration {
            api_type: GuiApiType::default_for_current_platform().unwrap(),
            is_floating: false,
        };
        gui.create(&handle, configuration).unwrap();
        let screen = LiveScreen::new(params, SettingsFile::none(), PresetFolder::none());
        let mut rig = Self {
            plugin,
            gui,
            screen,
            host,
        };
        rig.set_size(1200, 700);
        rig
    }

    /// The user clicks on the small keyboard, and the host's timer ticks.
    fn click(&mut self) {
        self.screen.handle(Input::Press {
            at: SIGN,
            button: Button::Left,
            modifiers: Modifiers::default(),
            time: Instant::now(),
        });
        let button = Button::Left;
        self.screen.handle(Input::Release { button });
        self.tick();
    }

    fn tick(&mut self) {
        let handle = self.plugin.plugin_handle();
        let timer: PluginTimer = handle.get_extension().unwrap();
        timer.on_timer(&handle, TIMER);
    }

    /// The screen shows or hides the keyboard, as it does once the window has its new size.
    fn window_is_resized(&mut self) {
        let (width, height) = self.size();
        self.screen.resize(width as u16, height as u16);
    }

    fn asked(&self) -> Vec<(u32, u32)> {
        std::mem::take(&mut self.host.asked.lock().unwrap())
    }

    fn size(&mut self) -> (u32, u32) {
        let size = self.gui.get_size(&self.plugin.plugin_handle()).unwrap();
        (size.width, size.height)
    }

    fn set_size(&mut self, width: u32, height: u32) {
        let size = GuiSize { width, height };
        let handle = self.plugin.plugin_handle();
        self.gui.set_size(&handle, size).unwrap();
    }

    fn adjust(&mut self, width: u32, height: u32) -> (u32, u32) {
        let size = GuiSize { width, height };
        let handle = self.plugin.plugin_handle();
        let size = self.gui.adjust_size(&handle, size).unwrap();
        (size.width, size.height)
    }

    fn shape(&mut self) -> (u32, u32) {
        let handle = self.plugin.plugin_handle();
        match self.gui.get_resize_hints(&handle).unwrap().strategy {
            AspectRatioStrategy::Preserve { width, height } => (width, height),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_window_gets_higher_by_the_keyboard_and_back() {
    let mut rig = Rig::new();
    rig.tick();
    assert_eq!(rig.asked(), [], "nobody has touched the keyboard");
    rig.click();
    assert_eq!(rig.asked(), [(1200, 800)], "as wide as before");
    assert_eq!((rig.size(), rig.shape()), ((1200, 800), (12, 8)));
    rig.window_is_resized();
    rig.tick();
    assert_eq!(rig.asked(), [], "once");

    // The host confirms, and then the user makes the window larger.
    rig.set_size(1200, 800);
    assert_eq!(rig.adjust(1500, 1000), (1500, 1000));
    assert_eq!(rig.adjust(0, 0), (720, 480));
    assert_eq!(rig.adjust(9999, 9999), (2880, 1920));
    rig.set_size(1440, 960);
    rig.click();
    assert_eq!(rig.asked(), [(1440, 840)]);
    assert_eq!((rig.size(), rig.shape()), ((1440, 840), (12, 7)));
}

#[test]
fn a_host_that_refuses_keeps_its_window() {
    let mut rig = Rig::new();
    rig.host.refuses.store(true, Ordering::Relaxed);
    rig.click();
    assert_eq!(rig.asked(), [(1200, 800)]);
    assert_eq!((rig.size(), rig.shape()), ((1200, 700), (12, 7)));
    rig.set_size(1200, 700);
    rig.tick();
    assert_eq!(rig.asked(), [], "it is not asked again and again");
    // The keyboard is there all the same, so the next click hides it: nothing to ask for.
    rig.screen.resize(1200, 700);
    let start = Instant::now();
    rig.screen.pass_time(start);
    rig.screen
        .pass_time(start + std::time::Duration::from_secs(1));
    let at = rig
        .screen
        .place(75.0 + SIGN.x * 1.25 * 0.875, SIGN.y * 1.25 * 0.875);
    assert!(at.distance(SIGN) < 1.0, "smaller, with room at both sides");
    rig.click();
    assert_eq!(rig.asked(), []);
}

/// Hosts may agree first and find out later that they cannot.
#[test]
fn a_host_may_take_the_room_back() {
    let mut rig = Rig::new();
    rig.click();
    assert_eq!(rig.size(), (1200, 800));
    assert_eq!(rig.adjust(1200, 700), (1200, 700));
    rig.set_size(1200, 700);
    assert_eq!((rig.size(), rig.shape()), ((1200, 700), (12, 7)));
}

#[test]
fn a_host_that_has_stopped_playing_is_woken() {
    let mut rig = Rig::new();
    let requests = |rig: &Rig| rig.host.process_requests.swap(0, Ordering::Relaxed);
    rig.tick();
    assert_eq!(requests(&rig), 0);
    rig.click();
    rig.window_is_resized();
    rig.tick();
    assert_eq!(requests(&rig), 1, "before the first key is pressed");
    rig.tick();
    assert_eq!(requests(&rig), 0);
    rig.screen.handle(Input::Press {
        at: Point::new(610.0, 600.0),
        button: Button::Left,
        modifiers: Modifiers::default(),
        time: Instant::now(),
    });
    rig.tick();
    assert_eq!(requests(&rig), 1);
}
