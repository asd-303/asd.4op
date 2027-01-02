//! What the host asks a plugin on its main thread, and what it is told there.

use crate::edit_events::report_edits;
use crate::flush_timer::FlushTimer;
use crate::plugin::Plugin;
use crate::window::Window;
use clack_extensions::state::{HostState, PluginStateImpl};
use clack_extensions::{audio_ports::*, note_ports::*, params::*};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use std::cell::RefCell;
use std::ffi::CStr;
use std::fmt::Write as _;
use std::io::{Read, Write as _};

pub struct MainThread<'a, P> {
    pub(crate) host: HostMainThreadHandle<'a>,
    plugin: &'a P,
    pub(crate) window: Option<Box<dyn Window + 'a>>,
    /// Runs from `create` to `destroy`, so for as long as there can be a window.
    pub(crate) flush_timer: RefCell<Option<FlushTimer<'a>>>,
}

impl<'a, P: Plugin> PluginMainThread<'a, P> for MainThread<'a, P> {
    fn on_main_thread(&self) {
        self.tell_changes();
    }
}

/// Has the host call the main thread if there is anything to tell it. For any thread, and as often as one
/// likes: it goes on until the main thread has told it.
pub(crate) fn ask_to_tell_changes(plugin: &impl Plugin, host: &HostSharedHandle) {
    if plugin.changes().are_waiting() {
        host.request_callback();
    }
}

impl<'a, P: Plugin> MainThread<'a, P> {
    pub(crate) fn new(host: HostMainThreadHandle<'a>, plugin: &'a P) -> Self {
        Self {
            host,
            plugin,
            window: P::WINDOW.map(|make| make(plugin, host)),
            flush_timer: RefCell::new(None),
        }
    }

    /// Asks the host to flush if there are edits it has not heard of. Harmless while it is
    /// processing: then the next block brings them anyway.
    pub(crate) fn request_flush_of_edits(&self) {
        if self.plugin.values().has_unreported_edits()
            && let Some(params) = self.host.get_extension::<HostParams>()
        {
            params.request_flush(&self.host.shared());
        }
    }

    /// Tells the host what has changed since the last time. Of the data once for each finished change, so
    /// that a host which keeps a step to undo for each keeps one for a whole drag.
    pub(crate) fn tell_changes(&self) {
        let changes = self.plugin.changes();
        if changes.take_data()
            && let Some(state) = self.host.get_extension::<HostState>()
        {
            state.mark_dirty(&self.host);
        }
        if changes.take_texts() {
            // Of the texts alone, the VST3 wrapper tells its host nothing.
            self.rescan(ParamRescanFlags::VALUES | ParamRescanFlags::TEXT);
        }
    }

    fn rescan(&self, flags: ParamRescanFlags) {
        if let Some(params) = self.host.get_extension::<HostParams>() {
            params.rescan(&self.host, flags);
        }
    }
}

impl<P: Plugin> PluginAudioPortsImpl for MainThread<'_, P> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input { 0 } else { 1 }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if !is_input && index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(1),
                name: b"main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl<P: Plugin> PluginNotePortsImpl for MainThread<'_, P> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input { 1 } else { 0 }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if is_input && index == 0 {
            writer.set(&NotePortInfo {
                id: ClapId::new(1),
                name: b"main",
                preferred_dialect: Some(NoteDialect::Clap),
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
            })
        }
    }
}

impl<P: Plugin> PluginMainThreadParams for MainThread<'_, P> {
    fn count(&self) -> u32 {
        self.plugin.values().table().params().len() as u32
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        let params = self.plugin.values().table().params();
        let Some(param) = params.get(param_index as usize) else {
            return;
        };
        let mut flags = ParamInfoFlags::IS_AUTOMATABLE;
        if param.steps {
            flags |= ParamInfoFlags::IS_STEPPED;
        }
        info.set(&ParamInfo {
            id: ClapId::new(param.id),
            flags,
            cookie: Default::default(),
            name: param.name.as_bytes(),
            module: param.group.as_bytes(),
            min_value: param.min,
            max_value: param.max,
            default_value: param.new,
        })
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        self.plugin.values().get(param_id.into())
    }

    fn value_to_text(
        &self,
        param_id: ClapId,
        value: f64,
        writer: &mut ParamDisplayWriter,
    ) -> std::fmt::Result {
        let values = self.plugin.values();
        let param = values.param(param_id.into());
        let meaning = param.ok_or(std::fmt::Error)?.meaning;
        writer.write_str(&meaning.text(value, values.rules()))
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        let values = self.plugin.values();
        let param = values.param(param_id.into())?;
        param.meaning.parse(text.to_str().ok()?, values.rules())
    }

    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        let values = self.plugin.values();
        for event in input {
            if let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event()
                && let Some(id) = e.param_id()
            {
                values.set(id.into(), e.value())
            }
        }
        report_edits(values, 0, output);
        ask_to_tell_changes(self.plugin, &self.host.shared());
    }
}

impl<P: Plugin> PluginStateImpl for MainThread<'_, P> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        output.write_all(&self.plugin.save())?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut state = Vec::new();
        input.read_to_end(&mut state)?;
        let values = self.plugin.values();
        let rules = values.rules();
        self.plugin.load(&state).map_err(PluginError::Message)?;
        // Last of all, as the host may call back from in there: all is loaded, and nothing is held.
        // Hosts that keep the values themselves, as Audio Unit hosts do, still have the old ones.
        let mut flags = ParamRescanFlags::VALUES;
        if values.rules() != rules {
            // The same value may have another text now.
            flags |= ParamRescanFlags::TEXT;
        }
        self.rescan(flags);
        Ok(())
    }
}
