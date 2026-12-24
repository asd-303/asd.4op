//! The program that opens a web page or a folder: how it is started, and what is left of it. The
//! tests on Linux put a script in the place of the system's own, so nothing is really opened.

use asd4op_clap::system_opener::command_to_open;
use std::ffi::OsStr;

const PAGE: &str = "https://example.org/a page/?a=1&b=2#$(part);";

#[test]
fn what_to_open_is_one_argument_of_a_fixed_program() {
    let command = command_to_open(OsStr::new(PAGE));
    let arguments: Vec<_> = command.get_args().collect();
    assert_eq!(arguments.last(), Some(&OsStr::new(PAGE)));
    let others = &arguments[..arguments.len() - 1];
    let other = command_to_open(OsStr::new("/another"));
    assert_eq!(
        others,
        &other.get_args().collect::<Vec<_>>()[..others.len()]
    );
    // Not looked for in the folder of the host or the project.
    let program = std::path::Path::new(command.get_program());
    assert!(program.is_absolute(), "{program:?}");
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use asd4op_clap::system_opener::{Opening, Progress, SystemOpener};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/system_opener");

    /// Opens with the script `xdg-open` in that folder. It writes what it got into the file.
    fn open(behaviour: &str) -> (Opening, PathBuf) {
        let report = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("opened-{behaviour}"));
        let _ = fs::remove_file(&report);
        let (own_report, behaviour) = (report.clone(), behaviour.to_string());
        let opener = SystemOpener::with(move |what| {
            let mut command = command_to_open(what);
            command
                .env("PATH", format!("{SCRIPTS}:/usr/bin:/bin"))
                .env("REPORT", &own_report)
                .env("BEHAVIOUR", &behaviour);
            command
        });
        (opener.open(OsStr::new(PAGE)).unwrap(), report)
    }

    /// Waits until there is something, for a few seconds.
    fn wait_for<T>(mut look: impl FnMut() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(found) = look() {
                return found;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "it never came");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn end_of(opening: &mut Opening) -> Progress {
        wait_for(|| {
            let progress = opening.progress(Instant::now());
            (progress != Progress::Running).then_some(progress)
        })
    }

    /// The lines of a report that is complete.
    fn lines(report: &Path) -> Vec<String> {
        wait_for(|| {
            let text = fs::read_to_string(report).ok()?;
            let lines: Vec<String> = text.lines().map(str::to_string).collect();
            (lines.last()? == "end").then_some(lines)
        })
    }

    fn is_there(process: u32) -> bool {
        Path::new(&format!("/proc/{process}")).exists()
    }

    #[test]
    fn the_program_gets_the_page_as_it_is() {
        let (mut opening, report) = open("succeed");
        assert_eq!(end_of(&mut opening), Progress::Opened);
        assert_eq!(lines(&report)[0], format!("1 {PAGE}"));
    }

    #[test]
    fn a_program_that_fails_is_noticed() {
        let (mut opening, _) = open("fail");
        assert_eq!(end_of(&mut opening), Progress::Failed);
        // As without the program, which on Linux need not be there.
        let without = SystemOpener::with(|what| {
            let mut command = command_to_open(what);
            command.env("PATH", "/nowhere");
            command
        });
        let mut opening = without.open(OsStr::new(PAGE)).unwrap();
        assert_eq!(end_of(&mut opening), Progress::Failed);
    }

    #[test]
    fn the_libraries_of_the_host_are_not_passed_on() {
        let command = command_to_open(OsStr::new(PAGE));
        let removed = |name: &str| {
            command
                .get_envs()
                .any(|change| change == (name.as_ref(), None))
        };
        for name in ["LD_LIBRARY_PATH", "LD_PRELOAD"] {
            assert!(removed(name), "{name}");
        }
    }

    /// Where nothing but the browser itself is there to open a page, `xdg-open` runs for as long
    /// as the browser.
    #[test]
    fn a_browser_goes_on_after_the_window_is_closed_and_nothing_dead_stays() {
        let (mut opening, report) = open("stay");
        let report = lines(&report);
        let [browser, helper] = [1, 2].map(|line| report[line].parse::<u32>().unwrap());
        assert_eq!(opening.progress(Instant::now()), Progress::Running);
        assert!(is_there(helper));

        let start = Instant::now();
        drop(opening);
        assert!(start.elapsed() < Duration::from_secs(1), "closing waits");
        assert!(!is_there(helper), "it was waited for");
        assert!(is_there(browser), "the browser was closed too");

        // The script ends by itself. It is not ours any more, so the system clears it away.
        wait_for(|| (!is_there(browser)).then_some(()));
    }

    #[test]
    fn a_program_that_runs_on_has_opened_the_page() {
        let (mut opening, _) = open("run-on");
        let later = Instant::now() + Duration::from_secs(60);
        assert_eq!(opening.progress(later), Progress::Opened);
    }
}
