//! `system_opener.rs` for a page in a browser: whoever runs the page opens the address.

use asd4op_ui::Instant;
use std::ffi::OsStr;
use std::io;
use std::sync::Arc;

type Open = dyn Fn(&OsStr) -> io::Result<()> + Send + Sync;

/// How to open something. The default is that nothing can be opened.
#[derive(Clone, Default)]
pub struct SystemOpener(Option<Arc<Open>>);

impl SystemOpener {
    pub fn none() -> Self {
        Self::default()
    }

    /// Opens with a function that does not wait.
    pub fn with(open: impl Fn(&OsStr) -> io::Result<()> + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(open)))
    }

    /// Only what is built into the plugin.
    pub fn open(&self, what: &'static OsStr) -> io::Result<Opening> {
        let open = self.0.as_ref().ok_or(io::ErrorKind::Unsupported)?;
        open(what)?;
        Ok(Opening)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Running,
    Opened,
    Failed,
}

/// Something that was opened.
pub struct Opening;

impl Opening {
    pub fn progress(&mut self, _now: Instant) -> Progress {
        Progress::Opened
    }
}
