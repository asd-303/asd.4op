//! What an author writes, and how clack sees it.

use crate::audio_thread::AudioThread;
use crate::event::{Event, Transport};
use crate::main_thread::MainThread;
use crate::window::MakeWindow;
use clack_extensions::audio_ports::PluginAudioPorts;
use clack_extensions::gui::PluginGui;
use clack_extensions::note_ports::PluginNotePorts;
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_extensions::timer::PluginTimer;
use clack_plugin::entry::DefaultPluginFactory;
use clack_plugin::plugin;
use clack_plugin::prelude::{
    HostMainThreadHandle, HostSharedHandle, PluginDescriptor, PluginError, PluginExtensions,
    PluginShared,
};
use plug_core::{Changes, ParamValues};
use std::ffi::CStr;
use std::marker::PhantomData;

/// What hosts read about a plugin before they load it.
pub struct Info {
    /// Hosts find the plugin of a song by it, so it never changes.
    pub id: &'static str,
    pub name: &'static str,
    pub vendor: &'static str,
    pub version: &'static str,
    pub description: &'static str,
    /// What kind it is, from `clack_plugin::plugin::features`.
    pub features: &'static [&'static CStr],
}

/// A plugin, as all threads share it. So its parts are values that change without waiting, such as
/// [`ParamValues`]. Those that the audio thread or a window needs are in an `Arc`.
///
/// [`PluginShared`] is clack's mark for such a type and asks for nothing: `impl PluginShared<'_> for ...`.
pub trait Plugin: for<'a> PluginShared<'a> + 'static {
    const INFO: Info;

    /// What opens its window. Without one the host shows knobs for the parameters.
    const WINDOW: Option<MakeWindow<Self>> = None;

    type Audio: Audio;

    /// A new one, as [`DefaultPluginFactory`] makes it.
    fn new() -> Self;

    fn values(&self) -> &ParamValues;

    /// What the host has yet to hear. It is told from the timer while there is a window, and otherwise
    /// after the next block or flush: there is no other moment at which a plugin may call it.
    fn changes(&self) -> &Changes;

    /// The state for a song, usually from [`ParamValues::save`].
    fn save(&self) -> Vec<u8>;

    /// Takes on a state, all of it or nothing: everything is read before anything is changed. The host
    /// hears of the new values afterwards.
    fn load(&self, state: &[u8]) -> Result<(), &'static str>;

    /// Called each time that the host gets ready to play.
    fn audio(&self, setup: &Setup) -> Self::Audio;
}

/// What the host says before it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub sample_rate: f64,
    /// No [`Stretch`] is longer, whatever the host does. At least 1.
    pub max_frames: usize,
}

/// Plays a plugin. All of it runs in the audio thread, so nothing here may wait or take memory.
///
/// A block is cut where its events lie. [`Self::block`] comes first, then the events of a sample in their
/// order, then [`Self::process`] up to the next ones. Automation is in the plugin's values by then.
///
/// If any of it panics, the plugin is silent until the host activates it again.
pub trait Audio: Send {
    /// The host begins to play.
    fn start(&mut self) {}

    /// A block begins, which may be one without samples.
    fn block(&mut self, _transport: &Transport) {}

    /// Something happens at the next sample.
    fn event(&mut self, _event: &Event) {}

    fn process(&mut self, stretch: &mut Stretch);

    /// Asked at the end of each block.
    fn next(&self) -> Next;

    /// The host stops. What sounds now is not to be heard when it starts again.
    fn stop(&mut self) {}
}

/// The samples up to the next event, at least one. They are silent, for the plugin to write over.
pub struct Stretch<'a> {
    pub left: &'a mut [f32],
    /// As long as the left side. `None` in a host that gives one channel, where both belong in the left.
    pub right: Option<&'a mut [f32]>,
}

/// What comes after a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Continue,
    /// All is silent, so the host need not go on until something happens.
    Sleep,
}

/// A [`Plugin`] as clack knows one.
pub struct Clap<P>(PhantomData<fn() -> P>);

impl<P: Plugin> plugin::Plugin for Clap<P> {
    type AudioProcessor<'a> = AudioThread<'a, P>;
    type Shared<'a> = P;
    type MainThread<'a> = MainThread<'a, P>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&P>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginParams>()
            .register::<PluginState>();
        if P::WINDOW.is_some() {
            builder.register::<PluginGui>().register::<PluginTimer>();
        }
    }
}

impl<P: Plugin> DefaultPluginFactory for Clap<P> {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new(P::INFO.id, P::INFO.name)
            .with_vendor(P::INFO.vendor)
            .with_version(P::INFO.version)
            .with_description(P::INFO.description)
            .with_features(P::INFO.features.iter().copied())
    }

    fn new_shared(_host: HostSharedHandle) -> Result<P, PluginError> {
        Ok(P::new())
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        plugin: &'a P,
    ) -> Result<MainThread<'a, P>, PluginError> {
        Ok(MainThread::new(host, plugin))
    }
}
