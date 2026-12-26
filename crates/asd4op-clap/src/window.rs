//! The window inside the host's: carries events to the screen and its pixels back.
//!
//! On X11 baseview runs the window on a thread of its own; nothing here touches the audio thread.

use crate::keyboard_focus::KeyboardFocus;
use crate::live_screen::LiveScreen;
use crate::window_focus::WindowFocus;
use crate::window_input::WindowInput;
use asd4op_ui::PixelArea;
use baseview::dpi::NativeSize;
use baseview::{
    DamageArea, Event, EventStatus, HandlerError, PlatformHandle, TimerHandle, Window,
    WindowContext, WindowEvent, WindowHandler, WindowSettings, WindowSize,
};
use softbuffer::{Context, Rect, SoftBufferError, Surface};
use std::cell::{Cell, RefCell};
use std::num::NonZeroU32;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How often the screen looks for changes made by the host or a project. Each look costs time
/// even when nothing changed, so it is no faster than it has to be.
const LOOK_INTERVAL: Duration = Duration::from_millis(33);

/// The pause between two pictures while the user moves something: with the time drawing takes,
/// 60 pictures a second or more. They are drawn right after the event instead of at baseview's
/// next frame, because on X11 that comes only at every second refresh of the display.
const SHORTEST_PAUSE: Duration = Duration::from_millis(12);

/// A window that is closed, and its thread ended, by the time it has been dropped.
pub(crate) struct ScreenWindow {
    window: Window,
    close: Arc<AtomicBool>,
}

impl ScreenWindow {
    /// Opens the window inside `parent`, hidden until the host shows it. `screen` is called on
    /// the window's thread.
    pub(crate) fn open(
        parent: &clack_extensions::gui::Window,
        size: NativeSize<u32>,
        screen: impl FnOnce() -> LiveScreen + Send + 'static,
    ) -> Result<Self, baseview::Error> {
        let settings = WindowSettings::new()
            .with_title("asd.4op")
            .with_size(size)
            .with_parent(parent);
        Self::create(settings, move |window, close| {
            WindowScreen::new(window, close, screen())
        })
    }

    fn create<H: WindowHandler>(
        settings: WindowSettings,
        handler: impl FnOnce(WindowContext, Arc<AtomicBool>) -> Result<H, HandlerError> + Send + 'static,
    ) -> Result<Self, baseview::Error> {
        let close = Arc::new(AtomicBool::new(false));
        let requested = Arc::clone(&close);
        let window = Window::create(settings, move |window| handler(window, requested))?;
        Ok(Self { window, close })
    }
}

impl Deref for ScreenWindow {
    type Target = Window;

    fn deref(&self) -> &Window {
        &self.window
    }
}

/// On X11, dropping a baseview 0.4.2 window that is still open can wait forever if its thread
/// has only just started, can show a hidden window, and can return before the thread has ended,
/// which can crash a host that then unloads the plugin. None of that applies to a window that
/// closed itself, so ask it to and wait. Elsewhere there is no thread and dropping is enough.
impl Drop for ScreenWindow {
    fn drop(&mut self) {
        self.close.store(true, Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        while self.window.is_open() && self.window.request_poll().is_ok() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The system's scale in the unit window sizes use, or 1 where it cannot be read.
pub(crate) fn system_scale() -> f64 {
    if NativeSize::<u32>::IS_LOGICAL {
        return 1.0;
    }
    // Only a window can tell. This one is never shown and closes again right here.
    let window = ScreenWindow::create(WindowSettings::new(), |window, close| {
        Ok(EmptyWindow { window, close })
    });
    window.map_or(1.0, |window| window.size().scale_factor)
}

struct EmptyWindow {
    window: WindowContext,
    close: Arc<AtomicBool>,
}

impl WindowHandler for EmptyWindow {
    fn draw(&self) -> Result<(), HandlerError> {
        Ok(())
    }

    fn poll(&self) {
        close_if_asked(&self.window, &self.close);
    }

    fn resized(&self, _new_size: WindowSize) -> Result<(), HandlerError> {
        Ok(())
    }

    fn on_event(&self, _event: Event) -> EventStatus {
        EventStatus::Ignored
    }
}

fn close_if_asked(window: &WindowContext, close: &AtomicBool) {
    if close.load(Ordering::Relaxed) {
        window.request_close();
    }
}

type WindowSurface = Surface<PlatformHandle, PlatformHandle>;

struct WindowScreen {
    window: WindowContext,
    close: Arc<AtomicBool>,
    screen: RefCell<LiveScreen>,
    input: RefCell<WindowInput>,
    keyboard: KeyboardFocus<WindowFocus>,
    /// `None` after it failed, until a new one can be made.
    surface: RefCell<Option<WindowSurface>>,
    /// The window may not show what the screen has drawn.
    stale: Cell<bool>,
    /// When the last picture was shown.
    updated: Cell<Instant>,
    /// The timer stops when its handle is dropped.
    _timer: TimerHandle,
}

fn new_surface(window: &WindowContext) -> Result<WindowSurface, SoftBufferError> {
    let handle = window.platform_handle();
    Surface::new(&Context::new(handle.clone())?, handle)
}

impl WindowScreen {
    fn new(
        window: WindowContext,
        close: Arc<AtomicBool>,
        screen: LiveScreen,
    ) -> Result<Self, HandlerError> {
        let surface = new_surface(&window)?;
        let timer = window.create_timer(LOOK_INTERVAL)?;
        Ok(Self {
            keyboard: KeyboardFocus::new(WindowFocus::new(window.clone())),
            window,
            close,
            screen: RefCell::new(screen),
            input: RefCell::default(),
            surface: RefCell::new(Some(surface)),
            stale: Cell::new(true),
            updated: Cell::new(Instant::now()),
            _timer: timer,
        })
    }

    /// Gives an event to the screen, also that of a `repeated` key. Returns whether it stays here.
    /// Other keys are for the host.
    fn pass_on(&self, event: &Event, repeated: bool) -> bool {
        let mut screen = self.screen.borrow_mut();
        let mut input = self.input.borrow_mut();
        let translated = input.translate(event, |x, y| screen.place(x, y));
        let used = translated.is_some_and(|input| screen.handle(input));
        match event {
            Event::Keyboard(key) => input.keeps(key, used, repeated),
            _ => used,
        }
    }

    /// Takes the keyboard or gives it back, if typing has just begun or ended.
    fn settle_keyboard(&self) {
        // Read first, so that nothing is borrowed if the system runs the event handler.
        let typing = self.screen.borrow().is_typing();
        self.keyboard.follow(typing);
    }

    /// Draws and shows what has changed, if anything.
    fn update(&self) {
        let size = self.window.size().physical;
        // X11 has no larger windows.
        let [width, height] = [size.width, size.height].map(|n| n.min(u16::MAX.into()) as u16);
        let mut screen = self.screen.borrow_mut();
        screen.resize(width, height);
        let mut changed = screen.update();
        if self.stale.get() {
            changed = vec![screen.whole()];
        }
        if changed.is_empty() {
            return;
        }
        let mut surface = self.surface.borrow_mut();
        if surface.is_none() {
            *surface = new_surface(&self.window).ok();
        }
        let shown = match &mut *surface {
            Some(surface) => show(surface, &screen, changed).is_ok(),
            None => false,
        };
        // After an error the window keeps what it shows, and the next update tries again with
        // a new surface. Closing the window would not help the user.
        self.stale.set(!shown);
        if !shown {
            *surface = None;
        }
        self.updated.set(Instant::now());
    }
}

/// Copies the changed areas of the screen into the window.
fn show(
    surface: &mut WindowSurface,
    screen: &LiveScreen,
    mut changed: Vec<PixelArea>,
) -> Result<(), SoftBufferError> {
    let whole = screen.whole();
    let Some(Rect { width, height, .. }) = rect(whole) else {
        return Ok(()); // A window without pixels.
    };
    surface.resize(width, height)?;
    let mut pixels = surface.buffer_mut()?;
    // Only a buffer that still holds the previous picture can do with parts.
    if pixels.age() != 1 {
        changed = vec![whole];
    }
    for area in &changed {
        screen.copy(*area, &mut pixels);
    }
    let damage: Vec<Rect> = changed.into_iter().filter_map(rect).collect();
    pixels.present_with_damage(&damage)
}

fn rect(area: PixelArea) -> Option<Rect> {
    Some(Rect {
        x: area.x.into(),
        y: area.y.into(),
        width: NonZeroU32::new(area.width.into())?,
        height: NonZeroU32::new(area.height.into())?,
    })
}

impl WindowHandler for WindowScreen {
    /// The system wants the window drawn. Without damage there is nothing to do: some X11
    /// servers make baseview ask all the time.
    fn draw(&self) -> Result<(), HandlerError> {
        if self.stale.get() {
            self.update();
        }
        Ok(())
    }

    fn damage(&self, _area: DamageArea) {
        self.stale.set(true);
    }

    fn poll(&self) {
        close_if_asked(&self.window, &self.close);
    }

    fn on_timer(&self, _timer: &TimerHandle) {
        self.screen.borrow_mut().pass_time(Instant::now());
        // The host can end typing too, by taking the number off the screen.
        self.settle_keyboard();
        self.update();
    }

    fn resized(&self, _new_size: WindowSize) -> Result<(), HandlerError> {
        // The next update reads the size itself.
        Ok(())
    }

    fn on_event(&self, event: Event) -> EventStatus {
        if matches!(event, Event::Window(WindowEvent::Unfocused)) && !self.keyboard.left() {
            return EventStatus::Ignored;
        }
        #[cfg(target_os = "linux")]
        let repeated = matches!(&event, Event::Keyboard(key)
            if self.keyboard.system().repeats(key.state.is_down()));
        // Elsewhere the host decides about the repeats of its keys.
        #[cfg(not(target_os = "linux"))]
        let repeated = false;
        let keep = self.pass_on(&event, repeated);
        self.settle_keyboard();
        #[cfg(target_os = "linux")]
        if matches!(event, Event::Keyboard(_)) && !keep {
            // Not the repeats of a held key: a host cannot tell those that it is sent from new
            // presses, and may play a note for each.
            self.keyboard.system().send_to_host();
        }
        // Events can come much faster than pictures. The timer shows what the last ones did.
        if self.updated.get().elapsed() >= SHORTEST_PAUSE {
            self.update();
        }
        if keep {
            EventStatus::Captured
        } else {
            EventStatus::Ignored
        }
    }
}
