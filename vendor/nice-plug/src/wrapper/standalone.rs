//! A standalone plugin target that directly connects to the system's audio and MIDI ports instead
//! of relying on a plugin host. This is mostly useful for quickly testing GUI changes.

use clap::{CommandFactory, FromArgMatches};
use nice_plug_core::plugin::Plugin;

use self::controller::{
    AudioControl, AudioRequest, BackendFactory, CpalFactory, DummyFactory, JackFactory,
    ObservedCounters, install_controller,
};
use super::util::setup_logger;
use std::sync::Arc;

mod backend;
mod config;
pub mod controller;
mod context;
mod wrapper;

// Re-exports for the root standalone integration (audio settings controller
// harness). These stay behind the `standalone` feature, so CLAP builds never
// see CPAL/device types.
pub use self::backend::{AnyBackend, Backend, CpalMidir, Dummy, IntoAnyBackend, Jack};
pub use self::config::{BackendType, WrapperConfig};
pub use self::wrapper::Wrapper;

/// Open an nice-plug plugin as a standalone application. If the plugin has an editor, this will open
/// the editor and block until the editor is closed. Otherwise this will block until SIGINT is
/// received. This is mainly useful for quickly testing plugin GUIs. In order to use this, you will
/// first need to make your plugin's main struct `pub` and expose a `lib` artifact in addition to
/// your plugin's `cdylib`:
///
/// ```toml
/// # Cargo.toml
///
/// [lib]
/// # The `lib` artifact is needed for the standalone target
/// crate-type = ["cdylib", "lib"]
/// ```
///
/// You can then create a `src/main.rs` file that calls this function:
///
/// ```ignore
/// // src/main.rs
///
/// use nice_plug::prelude::*;
///
/// use plugin_name::PluginName;
///
/// fn main() {
///     nice_export_standalone::<PluginName>();
/// }
/// ```
///
/// By default this will connect to the 'default' audio and MIDI ports. Use the command line options
/// to change this. `--help` lists all available options.
///
/// If the wrapped plugin fails to initialize or throws an error during audio processing, then this
/// function will return `false`.
pub fn nice_export_standalone<P: Plugin>() -> bool {
    // TODO: If the backend fails to initialize then the standalones will exit normally instead of
    //       with an error code. This should probably be changed.
    nice_export_standalone_with_args::<P, _>(std::env::args())
}

/// The same as [`nice_export_standalone()`], but with the arguments taken from an iterator instead
/// of using [`std::env::args()`].
pub fn nice_export_standalone_with_args<P: Plugin, Args: IntoIterator<Item = String>>(
    args: Args,
) -> bool {
    setup_logger::<P>();

    // Instead of parsing this directly, we need to take a bit of a roundabout approach to get the
    // plugin's name and vendor in here since they'd otherwise be taken from nice-plug's own
    // `Cargo.toml` file.
    let config = WrapperConfig::from_arg_matches(
        &WrapperConfig::command()
            .name(P::NAME)
            .author(P::VENDOR)
            .get_matches_from(args),
    )
    .unwrap_or_else(|err| err.exit());

    match config.backend {
        config::BackendType::Auto => {
            let observed = ObservedCounters::new();
            let result = backend::Jack::new::<P>(config.clone()).map(|backend| {
                crate::nice_log!("Using the JACK backend");
                let factory = Arc::new(JackFactory::new(config.clone()));
                run_wrapper::<P, _>(backend, config.clone(), Arc::clone(&observed), factory)
            });

            #[cfg(all(target_family = "unix", not(target_os = "macos")))]
            let result = result.or_else(|_| {
                match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::PipeWire) {
                    Ok(mut backend) => {
                        crate::nice_log!("Using the PipeWire backend");
                        backend.set_observed(Arc::clone(&observed));
                        let factory = Arc::new(CpalFactory::new(
                            cpal::HostId::PipeWire,
                            config.clone(),
                            Arc::clone(&observed),
                        ));
                        Ok(run_wrapper::<P, _>(
                            backend,
                            config.clone(),
                            Arc::clone(&observed),
                            factory,
                        ))
                    }
                    Err(err) => {
                        use nice_plug_core::nice_error;

                        nice_error!(
                            "Could not initialize either the JACK or the PipeWire backends, \
                             falling back to the ALSA backend: {err:#}"
                        );
                        Err(())
                    }
                }
            });
            #[cfg(all(target_family = "unix", not(target_os = "macos")))]
            let result = result.or_else(|_| {
                match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::Alsa) {
                    Ok(mut backend) => {
                        crate::nice_log!("Using the ALSA backend");
                        backend.set_observed(Arc::clone(&observed));
                        let factory = Arc::new(CpalFactory::new(
                            cpal::HostId::Alsa,
                            config.clone(),
                            Arc::clone(&observed),
                        ));
                        Ok(run_wrapper::<P, _>(
                            backend,
                            config.clone(),
                            Arc::clone(&observed),
                            factory,
                        ))
                    }
                    Err(err) => {
                        use nice_plug_core::nice_error;

                        nice_error!(
                            "Could not initialize either the JACK, PipeWire, or the ALSA \
                             backends, falling back to the dummy audio backend: {err:#}"
                        );
                        Err(())
                    }
                }
            });
            #[cfg(target_os = "macos")]
            let result = result.or_else(|_| {
                match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::CoreAudio) {
                    Ok(mut backend) => {
                        crate::nice_log!("Using the CoreAudio backend");
                        backend.set_observed(Arc::clone(&observed));
                        let factory = Arc::new(CpalFactory::new(
                            cpal::HostId::CoreAudio,
                            config.clone(),
                            Arc::clone(&observed),
                        ));
                        Ok(run_wrapper::<P, _>(
                            backend,
                            config.clone(),
                            Arc::clone(&observed),
                            factory,
                        ))
                    }
                    Err(err) => {
                        crate::nice_error!(
                            "Could not initialize either the JACK or the CoreAudio backends, \
                             falling back to the dummy audio backend: {err:#}"
                        );
                        Err(())
                    }
                }
            });
            #[cfg(target_os = "windows")]
            let result = result.or_else(|_| {
                match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::Wasapi) {
                    Ok(mut backend) => {
                        crate::nice_log!("Using the WASAPI backend");
                        backend.set_observed(Arc::clone(&observed));
                        let factory = Arc::new(CpalFactory::new(
                            cpal::HostId::Wasapi,
                            config.clone(),
                            Arc::clone(&observed),
                        ));
                        Ok(run_wrapper::<P, _>(
                            backend,
                            config.clone(),
                            Arc::clone(&observed),
                            factory,
                        ))
                    }
                    Err(err) => {
                        crate::nice_error!(
                            "Could not initialize either the JACK or the WASAPI backends, falling \
                             back to the dummy audio backend: {err:#}"
                        );
                        Err(())
                    }
                }
            });

            result.unwrap_or_else(|_| {
                crate::nice_error!(
                    "Falling back to the dummy audio backend, audio and MIDI will not work"
                );
                let factory = Arc::new(DummyFactory::new(config.clone()));
                run_wrapper::<P, _>(
                    backend::Dummy::new::<P>(config.clone()),
                    config,
                    ObservedCounters::new(),
                    factory,
                )
            })
        }
        config::BackendType::Jack => match backend::Jack::new::<P>(config.clone()) {
            Ok(backend) => {
                let factory = Arc::new(JackFactory::new(config.clone()));
                run_wrapper::<P, _>(backend, config, ObservedCounters::new(), factory)
            }
            Err(err) => {
                crate::nice_error!("Could not initialize the JACK backend: {:#}", err);
                false
            }
        },
        #[cfg(all(target_family = "unix", not(target_os = "macos")))]
        config::BackendType::Alsa => {
            let observed = ObservedCounters::new();
            match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::Alsa) {
                Ok(mut backend) => {
                    backend.set_observed(Arc::clone(&observed));
                    let factory = Arc::new(CpalFactory::new(
                        cpal::HostId::Alsa,
                        config.clone(),
                        Arc::clone(&observed),
                    ));
                    run_wrapper::<P, _>(backend, config, Arc::clone(&observed), factory)
                }
                Err(err) => {
                    crate::nice_error!("Could not initialize the ALSA backend: {:#}", err);
                    false
                }
            }
        }
        #[cfg(all(target_family = "unix", not(target_os = "macos")))]
        config::BackendType::PipeWire => {
            let observed = ObservedCounters::new();
            match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::PipeWire) {
                Ok(mut backend) => {
                    backend.set_observed(Arc::clone(&observed));
                    let factory = Arc::new(CpalFactory::new(
                        cpal::HostId::PipeWire,
                        config.clone(),
                        Arc::clone(&observed),
                    ));
                    run_wrapper::<P, _>(backend, config, Arc::clone(&observed), factory)
                }
                Err(err) => {
                    crate::nice_error!("Could not initialize the PipeWire backend: {:#}", err);
                    false
                }
            }
        }
        #[cfg(target_os = "macos")]
        config::BackendType::CoreAudio => {
            let observed = ObservedCounters::new();
            match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::CoreAudio) {
                Ok(mut backend) => {
                    backend.set_observed(Arc::clone(&observed));
                    let factory = Arc::new(CpalFactory::new(
                        cpal::HostId::CoreAudio,
                        config.clone(),
                        Arc::clone(&observed),
                    ));
                    run_wrapper::<P, _>(backend, config, Arc::clone(&observed), factory)
                }
                Err(err) => {
                    crate::nice_error!("Could not initialize the CoreAudio backend: {:#}", err);
                    false
                }
            }
        }
        #[cfg(target_os = "windows")]
        config::BackendType::Wasapi => {
            let observed = ObservedCounters::new();
            match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::Wasapi) {
                Ok(mut backend) => {
                    backend.set_observed(Arc::clone(&observed));
                    let factory = Arc::new(CpalFactory::new(
                        cpal::HostId::Wasapi,
                        config.clone(),
                        Arc::clone(&observed),
                    ));
                    run_wrapper::<P, _>(backend, config, Arc::clone(&observed), factory)
                }
                Err(err) => {
                    crate::nice_error!("Could not initialize the WASAPI backend: {:#}", err);
                    false
                }
            }
        }
        #[cfg(all(target_os = "windows", feature = "standalone-asio"))]
        config::BackendType::Asio => {
            let observed = ObservedCounters::new();
            match backend::CpalMidir::new::<P>(config.clone(), cpal::HostId::Asio) {
                Ok(mut backend) => {
                    backend.set_observed(Arc::clone(&observed));
                    let factory = Arc::new(CpalFactory::new(
                        cpal::HostId::Asio,
                        config.clone(),
                        Arc::clone(&observed),
                    ));
                    run_wrapper::<P, _>(backend, config, Arc::clone(&observed), factory)
                }
                Err(err) => {
                    crate::nice_error!("Could not initialize the ASIO backend: {:#}", err);
                    false
                }
            }
        }
        config::BackendType::Dummy => {
            let factory = Arc::new(DummyFactory::new(config.clone()));
            run_wrapper::<P, _>(
                backend::Dummy::new::<P>(config.clone()),
                config,
                ObservedCounters::new(),
                factory,
            )
        }
    }
}

fn run_wrapper<P: Plugin, B: Backend<P> + IntoAnyBackend<P>>(
    backend: B,
    config: WrapperConfig,
    observed: Arc<ObservedCounters>,
    factory: Arc<dyn BackendFactory<P>>,
) -> bool {
    // Install the editor-facing controller handle BEFORE the editor is created
    // (Wrapper::new builds the editor), so the boot closure can read it. The
    // manager thread is spawned after the wrapper exists; requests queue in the
    // bounded channel until then.
    let (control, rx) = AudioControl::pair();
    install_controller(control.clone());

    let wrapper = match Wrapper::<P, _>::new(backend, config.clone()) {
        Ok(wrapper) => wrapper,
        Err(err) => {
            crate::nice_error!("Failed to open editor: {}", err);
            return false;
        }
    };
    wrapper.set_observed(Arc::clone(&observed));

    // The manager owns enumeration/Apply off the audio and UI threads.
    {
        let mgr_wrapper = Arc::clone(&wrapper);
        let mgr_control = control.clone();
        let mgr_factory = Arc::clone(&factory);
        std::thread::spawn(move || {
            let manager = controller::AudioManager::<P, B>::new(
                mgr_wrapper,
                mgr_control,
                mgr_factory,
            );
            manager.run(rx);
        });
    }
    // Kick off the first capability refresh.
    let _ = control.request(AudioRequest::Refresh(0));

    // TODO: Add a repl while the application is running to interact with parameters
    match wrapper.run() {
        Ok(()) => true,
        Err(err) => {
            crate::nice_error!("Failed to open editor: {}", err);
            false
        }
    }
}
