mod cpal;
mod dummy;
mod jack;

use nice_plug_core::audio_setup::AuxiliaryBuffers;
use nice_plug_core::context::process::Transport;
use nice_plug_core::midi::PluginNoteEvent;

pub use self::cpal::CpalMidir;
pub use self::dummy::Dummy;
pub use self::jack::Jack;
pub use crate::buffer::Buffer;
pub use crate::plugin::Plugin;

use super::controller::ObservedCounters;
use std::sync::Arc;

/// A type-erased backend handle so the audio controller can replace the
/// wrapper's backend during an Apply without a `dyn Backend` (the `Backend::run`
/// signature is generic over the callback, so the trait is not dyn compatible).
pub enum AnyBackend {
    Jack(Jack),
    Cpal(CpalMidir),
    Dummy(Dummy),
}

/// Convert a concrete backend into the type-erased handle.
pub trait IntoAnyBackend<P: Plugin> {
    fn into_any(self) -> AnyBackend;
}

impl<P: Plugin> IntoAnyBackend<P> for Jack {
    fn into_any(self) -> AnyBackend {
        AnyBackend::Jack(self)
    }
}

impl<P: Plugin> IntoAnyBackend<P> for CpalMidir {
    fn into_any(self) -> AnyBackend {
        AnyBackend::Cpal(self)
    }
}

impl<P: Plugin> IntoAnyBackend<P> for Dummy {
    fn into_any(self) -> AnyBackend {
        AnyBackend::Dummy(self)
    }
}

impl AnyBackend {
    /// Share the bounded observation counters with the CPAL backend so its
    /// output callback records actual callback frame counts. JACK/Dummy do not
    /// report per-callback frames; the counters stay at zero for them.
    pub fn set_observed(&mut self, observed: Arc<ObservedCounters>) {
        match self {
            AnyBackend::Cpal(cpal) => cpal.set_observed(observed),
            AnyBackend::Jack(_) | AnyBackend::Dummy(_) => {}
        }
    }
}

impl<P: Plugin> Backend<P> for AnyBackend {
    fn run(
        &mut self,
        cb: impl FnMut(
            &mut Buffer,
            &mut AuxiliaryBuffers,
            Transport,
            &[PluginNoteEvent<P>],
            &mut Vec<PluginNoteEvent<P>>,
        ) -> bool
        + 'static
        + Send,
    ) {
        match self {
            AnyBackend::Jack(jack) => <Jack as Backend<P>>::run(jack, cb),
            AnyBackend::Cpal(cpal) => <CpalMidir as Backend<P>>::run(cpal, cb),
            AnyBackend::Dummy(dummy) => <Dummy as Backend<P>>::run(dummy, cb),
        }
    }
}

/// An audio+MIDI backend for the standalone wrapper.
pub trait Backend<P: Plugin>: 'static + Send + Sync {
    /// Start processing audio and MIDI on this thread. The process callback will be called whenever
    /// there's a new block of audio to be processed. The process callback receives the audio
    /// buffers for the wrapped plugin's outputs. Any inputs will have already been copied to this
    /// buffer. This will block until the process callback returns `false`.
    fn run(
        &mut self,
        cb: impl FnMut(
            &mut Buffer,
            &mut AuxiliaryBuffers,
            Transport,
            &[PluginNoteEvent<P>],
            &mut Vec<PluginNoteEvent<P>>,
        ) -> bool
        + 'static
        + Send,
    );
}
