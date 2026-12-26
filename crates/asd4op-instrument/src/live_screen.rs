//! The screen of one open window: shows the parameters as they are, and turns what the user
//! does into edits. It knows neither the window system nor the host, so tests can use it
//! without a display.

use crate::params::{Params, position};
use crate::preset_browser::PresetBrowser;
use crate::preset_library::PresetLibrary;
use crate::selection::Remembered;
use crate::settings::{Settings, SettingsFile};
use crate::system_opener::{Opening, Progress, SystemOpener};
use asd4op_ui::{
    Controls, DOWNLOADS, Edit, HEIGHT, Input, Instant, KEYBOARD_HEIGHT, PixelArea, Point, Redraw,
    Screen, View, WIDTH,
};
use std::ffi::OsStr;
use std::sync::Arc;
use std::time::Duration;

/// Around the picture, in a window of another shape. The top byte is opacity: on X11 baseview
/// opens windows with an alpha channel, and at zero the host's window would show through.
const BACKGROUND: u32 = 0xFF19_1816;

/// How long the window may take to get its new size when the keyboard is shown or hidden. Without a
/// new size by then, the screen makes do with the old one.
const PATIENCE: Duration = Duration::from_millis(200);

pub struct LiveScreen {
    params: Arc<Params>,
    settings: SettingsFile,
    controls: Controls,
    presets: PresetBrowser,
    opener: SystemOpener,
    /// The browser that is about to show the downloads.
    opening: Option<Opening>,
    /// The shared selection as the controls last followed or changed it.
    remembered: Remembered,
    window: (u16, u16),
    /// Missing until the window has a size.
    picture: Option<Picture>,
    /// The user did something, or a project was loaded, since the picture was last brought up
    /// to date.
    used: bool,
    /// The keyboard is about to be shown or hidden, with the time this was first noticed. Until the
    /// window has its new size, the screen stays as it is: it would only be there for a moment in
    /// the wrong one.
    changing: Option<(bool, Option<Instant>)>,
}

struct Picture {
    screen: Screen,
    scale: f64,
    /// The pixel of the window where the picture begins.
    corner: (u16, u16),
    /// What the picture shows, or `None` while it is still blank.
    shown: Option<Shown>,
}

struct Shown {
    view: View,
    values: Vec<f64>,
}

impl Picture {
    /// The largest that fits into the window, in its middle. The host decides how large the
    /// window is, and may choose a size that asd.4op did not offer.
    fn filling((width, height): (u16, u16), keyboard: bool) -> Self {
        let screen_height = HEIGHT + if keyboard { KEYBOARD_HEIGHT } else { 0.0 };
        let scale = (f64::from(width) / WIDTH).min(f64::from(height) / screen_height);
        let screen = if keyboard {
            Screen::with_keyboard(scale)
        } else {
            Screen::new(scale)
        };
        let corner = (
            width.saturating_sub(screen.width()) / 2,
            height.saturating_sub(screen.height()) / 2,
        );
        Self {
            // The screen may have limited the scale.
            scale: f64::from(screen.width()) / WIDTH,
            screen,
            corner,
            shown: None,
        }
    }
}

impl LiveScreen {
    pub fn new(
        params: Arc<Params>,
        settings: SettingsFile,
        presets: impl Into<PresetLibrary>,
    ) -> Self {
        let Settings {
            accent, keyboard, ..
        } = settings.load();
        let mut controls = Controls::new(accent);
        controls.show_keyboard(keyboard);
        if keyboard {
            params.keyboard.open();
        }
        let remembered = params.selection.get();
        controls.select(remembered.selection);
        let presets = PresetBrowser::new(Arc::clone(&params), presets.into(), &mut controls);
        Self {
            params,
            settings,
            controls,
            presets,
            opener: SystemOpener::none(),
            opening: None,
            remembered,
            window: (0, 0),
            picture: None,
            used: false,
            changing: None,
        }
    }

    /// With a way to open the page of the downloads.
    pub fn opening_with(self, opener: SystemOpener) -> Self {
        Self { opener, ..self }
    }

    /// Fits the screen into a window of this many pixels.
    pub fn resize(&mut self, width: u16, height: u16) {
        if self.window != (width, height) {
            self.window = (width, height);
            match self.changing.take() {
                Some((shown, _)) => self.show_keyboard(shown),
                None => self.fill_window(),
            }
        }
    }

    fn fill_window(&mut self) {
        let (width, height) = self.window;
        let keyboard = self.controls.shows_keyboard();
        self.picture =
            (width > 0 && height > 0).then(|| Picture::filling((width, height), keyboard));
    }

    /// Shows or hides the keyboard. The window should have the size for it.
    pub fn show_keyboard(&mut self, shown: bool) {
        self.controls.show_keyboard(shown);
        if shown {
            self.params.keyboard.open();
        } else {
            self.params.keyboard.close();
        }
        self.fill_window();
    }

    /// The place on the screen, in its logical pixels, that a pixel of the window shows.
    pub fn place(&self, x: f64, y: f64) -> Point {
        let (corner, scale) = match &self.picture {
            Some(picture) => (picture.corner, picture.scale),
            None => ((0, 0), 1.0),
        };
        Point::new(
            (x - f64::from(corner.0)) / scale,
            (y - f64::from(corner.1)) / scale,
        )
    }

    /// Acts on something the user did. Returns whether the screen had a use for it.
    pub fn handle(&mut self, input: Input) -> bool {
        self.follow_project();
        let params = &self.params;
        self.controls.show_drawn(params.all_drawn());
        let phases = params.all_phases();
        self.controls.show_phases(phases);
        self.controls.show_rules(params.rules());
        let response = self.controls.handle(input, &|id| params.get(id));
        let is_value = |edit: &Edit| matches!(edit, Edit::Set(..));
        let is_edited = response.drawn.is_some() || response.edits.iter().any(is_value);
        if !response.edits.is_empty() {
            params.at_once(|| {
                for edit in response.edits {
                    match edit {
                        Edit::Begin(id) => params.begin_edit(id),
                        Edit::Set(id, value) => params.edit(id, value),
                        Edit::End(id) => params.end_edit(id),
                    }
                }
            });
        }
        for play in response.played {
            params.keyboard.play(play);
        }
        if let Some(shown) = response.keyboard {
            self.settings.save_keyboard(shown);
            params.keyboard.ask_for_room(shown);
            self.changing = Some((shown, None));
        }
        if let Some(accent) = response.accent {
            self.settings.save_accent(accent);
        }
        if let Some((operator, levels)) = response.drawn {
            // With those that the levels were drawn over, also if a project has come in between.
            let phases = response.phases.map_or(phases[operator], |(_, new)| new);
            self.params
                .drawn_waves()
                .set_partials(operator, &levels, &phases);
        }
        if response.drawing_done {
            self.params.drawing_done();
        }
        if is_edited {
            self.presets.sound_edited(&mut self.controls);
        }
        if let Some(request) = response.preset {
            self.presets.carry_out(request, &mut self.controls);
        }
        let selection = self.controls.selection();
        if selection != self.remembered.selection {
            self.remembered = params.selection.select(self.remembered, selection);
        }
        if response.opens_downloads {
            self.open_downloads();
        }
        self.used = true;
        response.used
    }

    fn open_downloads(&mut self) {
        match self.opener.open(OsStr::new(DOWNLOADS)) {
            Ok(opening) => self.opening = Some(opening),
            Err(_) => self.controls.show_downloads_address(),
        }
    }

    /// Shows the address instead once it is known that the browser does not open.
    fn follow_opening(&mut self, now: Instant) {
        let progress = self.opening.as_mut().map(|opening| opening.progress(now));
        match progress {
            None | Some(Progress::Running) => return,
            Some(Progress::Opened) => {}
            Some(Progress::Failed) => {
                self.controls.show_downloads_address();
                self.used = true;
            }
        }
        self.opening = None;
    }

    /// Goes to the selection and the preset of a project that was loaded since the last look.
    fn follow_project(&mut self) {
        let latest = self.params.selection.get();
        if latest != self.remembered {
            self.remembered = latest;
            self.controls.select(latest.selection);
            self.used = true;
        }
        if self.presets.follow_project(&mut self.controls) {
            self.used = true;
        }
    }

    /// Whether something is being typed, so that keys are needed.
    pub fn is_typing(&self) -> bool {
        self.controls.is_typing(&|id| self.params.get(id))
    }

    /// To be called often: ends a turn of the wheel once it is over, and the wait for a window of
    /// another size, and sees whether the browser has opened.
    pub fn pass_time(&mut self, now: Instant) {
        if let Some((shown, since)) = &mut self.changing {
            let (shown, since) = (*shown, *since.get_or_insert(now));
            if now.saturating_duration_since(since) >= PATIENCE {
                self.changing = None;
                self.show_keyboard(shown);
            }
        }
        self.follow_opening(now);
        if self.controls.wheel_turns() {
            self.handle(Input::TimePassed { now });
        }
    }

    /// Brings the picture up to date with the user, the host and the project, and returns the
    /// areas of the window that changed. Cheap when nothing did: it then only reads the values.
    pub fn update(&mut self) -> Vec<PixelArea> {
        self.follow_project();
        let Some(picture) = &mut self.picture else {
            return Vec::new();
        };
        if self.controls.shows_keyboard() && self.controls.show_played(self.params.keyboard.look())
        {
            self.used = true;
        }
        let drawn = self.params.all_drawn();
        let phases = self.params.all_phases();
        let rules = self.params.rules();
        if let Some(shown) = &picture.shown
            && !self.used
            && self.params.all().eq(shown.values.iter().copied())
            && shown.view.drawn == drawn
            && shown.view.phases == phases
            && shown.view.patch.rules == rules
        {
            return Vec::new();
        }
        self.used = false;
        self.controls.show_drawn(drawn);
        self.controls.show_phases(phases);
        self.controls.show_rules(rules);

        let values: Vec<f64> = self.params.all().collect();
        let table = self.params.table();
        // The view takes a value that is no number as the default.
        let view = self
            .controls
            .view(&|id| position(table, id).map_or(f64::NAN, |place| values[place]));
        let redraw = match &picture.shown {
            Some(shown) => Redraw::between(&shown.view, &view),
            None => Redraw::All,
        };
        let areas = match redraw {
            Redraw::All => {
                picture.screen.draw(&view);
                vec![whole(self.window)]
            }
            Redraw::Parts(parts) => parts
                .into_iter()
                .filter_map(|part| picture.screen.draw_part(&view, part))
                .filter_map(|area| in_window(area, picture.corner, self.window))
                .collect(),
        };
        picture.shown = Some(Shown { view, values });
        areas
    }

    /// All of the window, for when it has lost what it showed.
    pub fn whole(&self) -> PixelArea {
        whole(self.window)
    }

    /// Copies an area into the window's pixels, which are rows from the top without gaps, each
    /// pixel a number of the form `0xFFRRGGBB`.
    pub fn copy(&self, area: PixelArea, pixels: &mut [u32]) {
        let Some(picture) = &self.picture else { return };
        let (corner_x, corner_y) = (usize::from(picture.corner.0), usize::from(picture.corner.1));
        let (left, width) = (usize::from(area.x), usize::from(area.width));
        // The part of the area's rows that the picture covers, with margins at both sides.
        let margin = corner_x.saturating_sub(left).min(width);
        let skipped = (left + margin).saturating_sub(corner_x);

        let picture_row = usize::from(picture.screen.width()) * 4;
        let window_row = usize::from(self.window.0);
        let rows = pixels
            .chunks_exact_mut(window_row)
            .enumerate()
            .skip(usize::from(area.y))
            .take(usize::from(area.height));
        for (y, row) in rows {
            let row = &mut row[left..left + width];
            let from = y
                .checked_sub(corner_y)
                .and_then(|y| picture.screen.pixels().chunks_exact(picture_row).nth(y))
                .and_then(|colours| colours.get(4 * skipped..))
                .unwrap_or_default();
            let (from, _) = from.as_chunks::<4>();
            row[..margin].fill(BACKGROUND);
            let covered = from.len().min(width - margin);
            for (pixel, [r, g, b, _]) in row[margin..].iter_mut().zip(from) {
                *pixel = u32::from_be_bytes([0xFF, *r, *g, *b]);
            }
            row[margin + covered..].fill(BACKGROUND);
        }
    }
}

fn whole((width, height): (u16, u16)) -> PixelArea {
    PixelArea {
        x: 0,
        y: 0,
        width,
        height,
    }
}

/// An area of the picture as one of the window. In a tiny window, where the picture has
/// reached its smallest size, it may lie outside.
fn in_window(area: PixelArea, corner: (u16, u16), window: (u16, u16)) -> Option<PixelArea> {
    let (x, y) = (area.x + corner.0, area.y + corner.1);
    let width = area.width.min(window.0.saturating_sub(x));
    let height = area.height.min(window.1.saturating_sub(y));
    (width > 0 && height > 0).then_some(PixelArea {
        x,
        y,
        width,
        height,
    })
}
