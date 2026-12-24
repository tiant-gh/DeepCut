// SPDX-License-Identifier: MIT OR Apache-2.0

//! TorrentPlayer's Tauri application shell.
//!
//! This crate wires the backend crates into a Tauri app: it registers IPC commands,
//! configures logging, and owns application state. Business logic lives in the
//! `torrentplayer-*` crates so it can be tested without a webview.
//!
//! Every IPC command validates its arguments on the Rust side; the frontend is never
//! trusted. The full IPC contract is documented in `docs/ipc.md`.

// `deny` rather than `forbid`: `window.rs` makes two WebView2 COM calls that need `unsafe`, each
// allowed locally with a `// SAFETY:` comment. The Touch ID bridge also has a narrow, documented FFI call.
#![deny(unsafe_code)]

mod airplay;
mod audio;
mod cache;
mod commands;
mod convert;
mod core;
mod details;
mod downloads;
mod error;
mod latest;
mod library;
mod media;
#[cfg(test)]
mod migrate;
mod network;
mod pieces;
mod prefetch;
mod preload;
mod preview;
mod privacy;
mod queue;
mod search;
mod settings;
mod sources;
mod subtitles;
mod thumbnails;
mod updates;
mod window;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context as _;
use tauri::Manager as _;
use torrentplayer_settings::LogLevel;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;

pub use commands::AppInfo;
pub use error::{ErrorKind, IpcError};

/// Environment variable naming a folder that holds a separate profile (settings, queue, and
/// downloads) instead of the usual per-user folders, for tests and portable installs. The
/// webview's own data follows `WEBVIEW2_USER_DATA_FOLDER` on Windows.
pub const PROFILE_ENV_VAR: &str = "DRIFT_PROFILE_DIR";

/// Where the app keeps its files.
struct Folders {
    /// Settings.
    config: PathBuf,
    /// The queue, the library, and the DHT routing tables.
    data: PathBuf,
    /// The default download folder: `DeepCut` in the user's Downloads folder.
    downloads: PathBuf,
}

impl Folders {
    /// The per-user folders, or the subfolders of [`PROFILE_ENV_VAR`] when it names an
    /// absolute path.
    fn resolve(app: &tauri::App) -> tauri::Result<Self> {
        if let Some(root) = std::env::var_os(PROFILE_ENV_VAR).map(PathBuf::from) {
            if root.is_absolute() {
                tracing::info!("using the profile folder from {PROFILE_ENV_VAR}");
                return Ok(Self {
                    config: root.join("config"),
                    data: root.join("data"),
                    downloads: root.join("local").join("downloads"),
                });
            }
            tracing::warn!("ignoring {PROFILE_ENV_VAR}: not an absolute path");
        }
        let local_data = app.path().app_local_data_dir()?;
        // Systems without a Downloads folder keep downloads with the app's own data.
        let downloads = app.path().download_dir().map_or_else(
            |_| local_data.join("downloads"),
            |dir| {
                // Keep installed libraries and their verified pieces in place on upgrade.
                let legacy = dir.join("Drift");
                if legacy.is_dir() {
                    legacy
                } else {
                    dir.join("DeepCut")
                }
            },
        );
        let folders = Self {
            config: app.path().app_config_dir()?,
            data: app.path().app_data_dir()?,
            downloads,
        };
        // Independent profile: never import or move folders from another app.
        Ok(folders)
    }
}

/// Builds and runs the Tauri application until the last window closes.
///
/// # Errors
///
/// Returns an error if the Tauri runtime fails to start, for example when the
/// system webview is missing.
#[allow(
    clippy::too_many_lines,
    reason = "the builder keeps all command and managed-state wiring auditable in one place"
)]
pub fn run() -> anyhow::Result<()> {
    let log = init_tracing();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting DeepCut");

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .setup(move |app| {
            let folders = Folders::resolve(app)?;
            let settings = settings::SettingsState::load(
                folders.config.clone(),
                folders.downloads.clone(),
                log,
            );
            let library = library::LibraryState::new(folders.data.clone());
            let queue = queue::QueueState::new(folders.data.clone());
            let loaded_queue = queue.load();
            settings
                .run_startup_maintenance((!loaded_queue.degraded).then_some(&loaded_queue.queue));
            let saved_queue = loaded_queue.queue;
            // The network manager starts before anything can connect, and then follows the
            // network settings, so no traffic ever leaves outside the selected mode.
            let network = network::start(&settings.current(), settings.secrets().as_ref())?;
            network::follow(
                app.handle(),
                &network,
                settings.subscribe(),
                settings.secrets(),
            );
            let mut engine_config = settings.engine_config();
            engine_config.dht_state_dir = Some(folders.data.join("dht"));
            app.manage(core::AppState::new(engine_config, network.clone()));
            app.manage(settings);
            app.manage(search::SearchState::new(network.clone()));
            app.manage(network::NetworkState::new(network));
            network::watch_public_ip(app.handle());
            app.manage(preload::PreloadState::default());
            app.manage(prefetch::PrefetchState::default());
            app.manage(thumbnails::ThumbnailState::default());
            app.manage(downloads::DownloadsState::new(saved_queue));
            app.manage(library);
            app.manage(queue);
            app.manage(preview::PreviewState::default());
            app.manage(media::MediaToolsState::default());
            downloads::start(app.handle());
            window::show_eventually(app.handle());
            Ok(())
        })
        .on_page_load(window::on_page_load)
        .on_window_event(window::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            updates::check_for_updates,
            updates::install_update,
            privacy::unlock_adult_content,
            privacy::lock_adult_content,
            search::find_poster,
            search::recent_listings,
            search::title_info,
            search::title_ratings,
            search::catalog_page,
            search::film_press,
            search::available_listings,
            downloads::reveal_download,
            commands::add_torrent_link,
            commands::add_torrent_file,
            commands::start_stream,
            commands::report_playback,
            commands::record_player_metric,
            commands::stream_stats,
            audio::stream_audio,
            convert::convert_audio,
            airplay::airplay_movie,
            subtitles::stream_subtitles,
            subtitles::find_subtitles,
            subtitles::subtitle_timeline,
            subtitles::load_subtitles,
            subtitles::parse_subtitles,
            commands::stop_stream,
            commands::dev_autoplay,
            search::search_torrents,
            search::search_torrents_progressive,
            search::cancel_search,
            prefetch::prefetch_torrents,
            thumbnails::fetch_thumbnails,
            thumbnails::preview_frame,
            details::torrent_details,
            details::open_link,
            preload::preload_status,
            queue::load_queue,
            queue::save_queue,
            queue::preload_next,
            queue::queue_readiness,
            downloads::queue_downloads,
            downloads::file_save_status,
            commands::link_use,
            library::library_items,
            library::remove_library_torrent,
            preview::preview_file,
            preview::stop_preview,
            media::seek_thumbnail,
            media::media_tools,
            media::choose_ffmpeg_dir,
            settings::get_settings,
            settings::update_settings,
            settings::set_secret,
            settings::clear_secret,
            settings::secret_status,
            settings::cache_usage,
            settings::clear_cache,
            settings::choose_download_dir,
            network::network_status,
            network::recheck_network,
            network::validate_wireguard_config,
            network::import_wireguard_config,
            network::check_connection,
            network::public_ip,
        ])
        .build(tauri::generate_context!())
        .context("failed to start the Tauri application")?
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                shut_down(app);
            }
        });
    Ok(())
}

/// The longest TorrentPlayer waits for final progress and engine cleanup when it exits.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

/// Stops the stream engine, if it started, so an unplayed preload's cache is deleted now rather
/// than at the next start. Waits at most [`SHUTDOWN_TIMEOUT`], since exiting must not hang.
fn shut_down(app: &tauri::AppHandle) {
    let Some(core) = app
        .try_state::<core::AppState>()
        .and_then(|state| state.started().cloned())
    else {
        return;
    };
    let library = app
        .try_state::<library::LibraryState>()
        .map(|state| state.inner().clone());
    // Keep the whole cleanup task off the event-loop thread as well: even an incidental
    // synchronous operation in engine cleanup must not prevent the exit deadline from firing.
    let shutdown = tauri::async_runtime::spawn(async move {
        let progress = async {
            if let Some(library) = library {
                let core = std::sync::Arc::clone(&core);
                let saved = tokio::task::spawn_blocking(move || {
                    let progress: Vec<_> = core
                        .streams
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .values()
                        .filter_map(|stream| {
                            stream.progress.position_secs.map(|position| {
                                (
                                    stream.media.clone(),
                                    position,
                                    stream.progress.duration_secs,
                                    library.revision(),
                                )
                            })
                        })
                        .collect();
                    for (media, position, duration, revision) in progress {
                        library.record_sync(&media, position, duration, revision);
                    }
                })
                .await;
                if let Err(error) = saved {
                    tracing::warn!(%error, "playback progress shutdown worker failed");
                }
            }
        };
        tokio::join!(progress, core.engine.shutdown());
    });
    let stopped = tauri::async_runtime::block_on(async move {
        tokio::time::timeout(SHUTDOWN_TIMEOUT, shutdown).await
    });
    match stopped {
        Ok(Ok(())) => tracing::info!("stream engine stopped"),
        Ok(Err(error)) => tracing::warn!(%error, "shutdown cleanup task failed"),
        Err(_) => tracing::warn!("shutdown cleanup did not stop in time; exiting anyway"),
    }
}

/// Configures `tracing` output. `RUST_LOG` sets the level if present; otherwise the log level
/// setting does, through the returned applier (default `info` until settings load).
fn init_tracing() -> Option<settings::LogApplier> {
    // `try_init` fails only if a subscriber is already set, which is harmless.
    if let Ok(filter) = EnvFilter::try_from_default_env() {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
        return None;
    }
    let (filter, handle) = tracing_subscriber::reload::Layer::new(EnvFilter::new("info"));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .try_init();
    Some(Box::new(move |level: LogLevel| {
        if let Err(error) = handle.reload(EnvFilter::new(level.directive())) {
            tracing::warn!(%error, "could not change the log level");
        }
    }))
}
