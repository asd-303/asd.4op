//! Opens something outside of the host, such as a web page, with the program that the system has for
//! it. Not for the audio thread.
//!
//! Only what is built into the plugin can be opened:
//!
//! ```
//! # use plug_core::system_opener::SystemOpener;
//! # use std::ffi::OsStr;
//! fn open_page(opener: &SystemOpener) {
//!     let _ = opener.open(OsStr::new("https://example.org"));
//! }
//! ```
//!
//! Nothing that a song or a preset says, since whoever made that could be anyone. This does not compile:
//!
//! ```compile_fail
//! # use plug_core::system_opener::SystemOpener;
//! # use std::ffi::OsStr;
//! fn open_page(opener: &SystemOpener, in_a_song: &str) {
//!     let _ = opener.open(OsStr::new(in_a_song));
//! }
//! ```

use std::ffi::OsStr;
use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A program that runs for longer has found something to open with: it fails sooner than that.
const LONGEST_FAILURE: Duration = Duration::from_secs(10);

type CommandFor = dyn Fn(&OsStr) -> Command + Send + Sync;

/// How to open something. The default is that nothing can be opened, so that only the plugin in a
/// real host ever does.
#[derive(Clone, Default)]
pub struct SystemOpener(Option<Arc<CommandFor>>);

impl SystemOpener {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn of_system() -> Self {
        Self::with(command_to_open)
    }

    /// Runs the command that is made for what is to be opened.
    pub fn with(command_for: impl Fn(&OsStr) -> Command + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(command_for)))
    }

    /// Starts to open a web address that is built into the plugin. Does not wait for it.
    pub fn open(&self, what: &'static OsStr) -> io::Result<Opening> {
        let command_for = self.0.as_ref().ok_or(io::ErrorKind::Unsupported)?;
        Ok(Opening {
            program: command_for(what).spawn()?,
            started: Instant::now(),
        })
    }
}

/// The system's own program, with what to open as one argument that no shell reads.
#[cfg(unix)]
pub fn command_to_open(what: &OsStr) -> Command {
    use std::os::unix::process::CommandExt;

    const OPENER: &str = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    // A shell in between that only waits and passes the result on. Where `xdg-open` is the browser
    // itself, it runs for as long as the user has that open. Then the shell can be ended with the
    // browser left running, and the system clears that away instead of the host.
    const WAIT_FOR_IT: &str = r#""$@"; exit $?"#;

    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", WAIT_FOR_IT, "sh", OPENER])
        .arg(what)
        // Not ended together with a host that is stopped from its terminal.
        .process_group(0);
    if cfg!(target_os = "linux") {
        // A host may bring libraries of its own, which other programs do not work with.
        command.env_remove("LD_LIBRARY_PATH");
        command.env_remove("LD_PRELOAD");
    }
    quiet(command)
}

/// The system's own program, with what to open as one argument. By its whole path, because Windows
/// would look for it in the host's folder first.
#[cfg(windows)]
pub fn command_to_open(what: &OsStr) -> Command {
    use std::path::PathBuf;

    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    let windows = windows.filter(|path| path.is_absolute());
    let windows = windows.unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut command = Command::new(windows.join(r"System32\rundll32.exe"));
    command.arg("url.dll,FileProtocolHandler").arg(what);
    quiet(command)
}

/// Keeps what the program says out of the host's own output.
fn quiet(mut command: Command) -> Command {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Running,
    Opened,
    Failed,
}

/// A program that was started to open something. Dropping it leaves alone what was opened.
pub struct Opening {
    program: Child,
    started: Instant,
}

impl Opening {
    /// How far it is. Never waits.
    pub fn progress(&mut self, now: Instant) -> Progress {
        match self.program.try_wait() {
            Ok(Some(status)) if status.success() => Progress::Opened,
            Ok(Some(_)) => Progress::Failed,
            Ok(None) if now.saturating_duration_since(self.started) < LONGEST_FAILURE => {
                Progress::Running
            }
            Ok(None) => Progress::Opened,
            // The host collects the results of all programs itself, so this one is not known.
            Err(_) => Progress::Opened,
        }
    }
}

/// On Unix a program that has ended stays in the system's list until somebody asks for its result.
/// Only the shell in between is ended here, so this takes no time.
#[cfg(unix)]
impl Drop for Opening {
    fn drop(&mut self) {
        if let Ok(None) = self.program.try_wait() {
            let _ = self.program.kill();
            let _ = self.program.wait();
        }
    }
}
