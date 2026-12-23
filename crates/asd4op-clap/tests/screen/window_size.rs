//! The window opens as large as the user left it, on whatever screen.

use crate::rig::*;
use clack_extensions::gui::GuiApiType;

/// Where the system scales the window itself, hosts give no scale.
fn hosts_give_a_scale() -> bool {
    let api = GuiApiType::default_for_current_platform().unwrap();
    !api.uses_logical_size()
}

#[test]
fn the_size_is_remembered_after_closing() {
    if !hosts_give_a_scale() {
        return;
    }
    let settings = TestSettings::new();
    let mut window = HostWindow::open(&settings, 1.0);
    assert_eq!(window.size(), (960, 560));
    window.set_size((1200, 700));
    assert_eq!(settings.file().load().width, 960, "not while it is open");
    window.close();
    assert_eq!(settings.file().load().width, 1200);

    let mut other = HostWindow::open(&settings, 1.0);
    assert_eq!(other.size(), (1200, 700));
    // The first one opens again.
    window.create();
    window.set_scale(1.0);
    assert_eq!(window.size(), (1200, 700));
}

#[test]
fn a_window_that_was_not_resized_saves_nothing() {
    if !hosts_give_a_scale() {
        return;
    }
    let settings = TestSettings::new();
    let mut window = HostWindow::open(&settings, 1.5);
    // Hosts confirm the size they were given.
    let size = window.size();
    window.set_size(size);
    settings.file().save_width(1200);
    window.close();
    assert_eq!(settings.file().load().width, 1200);
}

#[test]
fn a_remembered_size_grows_with_the_scale() {
    if !hosts_give_a_scale() {
        return;
    }
    let settings = TestSettings::new();
    let mut window = HostWindow::open(&settings, 2.0);
    assert_eq!(window.size(), (1920, 1120));
    window.set_size((2400, 1400));
    // Moved to another screen, and back.
    window.set_scale(1.0);
    assert_eq!(window.size(), (1200, 700));
    window.set_scale(2.0);
    assert_eq!(window.size(), (2400, 1400));
    window.close();
    assert_eq!(settings.file().load().width, 1200);
}

#[test]
fn the_limits_do_not_change_what_is_remembered() {
    if !hosts_give_a_scale() {
        return;
    }
    let settings = TestSettings::new();
    settings.file().save_width(1440);
    let mut window = HostWindow::open(&settings, 3.0);
    assert_eq!(window.size(), (2880, 1680), "300 % at most");
    window.set_size((2880, 1680));
    window.set_scale(1.0);
    assert_eq!(window.size(), (1440, 840));
    settings.file().save_width(120);
    let mut small = HostWindow::open(&settings, 1.0);
    assert_eq!(small.size(), (720, 420), "75 % at least");
}

/// Every size at every usual scale is exactly the same after closing and opening.
#[test]
fn sizes_come_back_to_the_pixel() {
    if !hosts_give_a_scale() {
        return;
    }
    let settings = TestSettings::new();
    for scale in [1.0, 1.25, 1.37, 1.5, 2.0, 3.0] {
        let mut window = HostWindow::open(&settings, scale);
        for steps in 60..=240 {
            let size = (steps * 12, steps * 7);
            window.set_size(size);
            window.close();
            window.create();
            window.set_scale(scale);
            assert_eq!(window.size(), size, "at {scale}");
        }
    }
}
