// SPDX-License-Identifier: MIT OR Apache-2.0

//! The webview can request a check or approve a version, never supply an installer.

use std::time::Duration;

use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt as _};
use tokio::sync::Mutex;

use crate::{ErrorKind, IpcError, network::NetworkState};

#[derive(Default)]
pub(crate) struct Updates {
    pending: Mutex<Option<Update>>,
}

fn busy() -> IpcError {
    IpcError::invalid("An update operation is already in progress.")
}

fn release_url(version: &str, suffix: &str) -> String {
    let repo = env!("CARGO_PKG_REPOSITORY");
    format!("{repo}/releases/download/v{version}/DeepCut-{version}-{suffix}")
}

#[tauri::command]
pub(crate) async fn check_for_updates(
    app: AppHandle,
    state: State<'_, Updates>,
    network: State<'_, NetworkState>,
) -> Result<Option<String>, IpcError> {
    let mut pending = state.pending.try_lock().map_err(|_| busy())?;
    *pending = None;
    let suffix = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "Windows-x64-Setup.exe",
        ("macos", "aarch64" | "x86_64") => "macOS-universal.app.tar.gz",
        _ => {
            return Err(IpcError::invalid(
                "No updates are published for this platform.",
            ));
        }
    };
    let key = option_env!("TAURI_SIGNING_PUBLIC_KEY")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| IpcError::invalid("This build is not configured for signed updates."))?;
    if !network.network.status().traffic_allowed {
        return Err(IpcError::new(
            ErrorKind::KillSwitch,
            "Network access is paused.",
        ));
    }
    let proxy = network.network.public_http_proxy().map_err(|_| {
        IpcError::new(
            ErrorKind::NetworkUnavailable,
            "Could not configure the update connection.",
        )
    })?;
    let builder = app
        .updater_builder()
        .pubkey(key)
        .timeout(Duration::from_secs(20))
        .configure_client(move |client| client.https_only(true).proxy(proxy.clone()));
    // NSIS exits the process without sending Tauri's normal Exit event.
    #[cfg(windows)]
    let builder = builder.on_before_exit(move || {
        crate::shut_down(&app);
        app.cleanup_before_exit();
    });
    let updater = builder.build().map_err(|e| IpcError::internal(&e))?;
    let Some(mut update) = updater.check().await.map_err(|_| {
        IpcError::new(
            ErrorKind::NetworkUnavailable,
            "Could not check for updates on GitHub.",
        )
    })?
    else {
        return Ok(None);
    };
    if update.download_url.as_str() != release_url(&update.version, suffix)
        || update.signature.trim().is_empty()
    {
        return Err(IpcError::invalid(
            "The release does not contain a valid DeepCut update.",
        ));
    }
    update.timeout = Some(Duration::from_secs(600));
    let version = update.version.clone();
    *pending = Some(update);
    Ok(Some(version))
}

#[tauri::command]
pub(crate) async fn install_update(
    app: AppHandle,
    state: State<'_, Updates>,
    version: String,
    progress: Channel<u64>,
) -> Result<(), IpcError> {
    let mut pending = state.pending.try_lock().map_err(|_| busy())?;
    let update = pending
        .take()
        .filter(|update| update.version == version)
        .ok_or_else(|| IpcError::invalid("Check for updates again before installing."))?;
    let mut received = 0_u64;
    let mut percent = 0;
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                if let Some(size) = total.filter(|&n| n > 0) {
                    let next = (received * 100 / size).min(100);
                    if next > percent {
                        percent = next;
                        let _ = progress.send(percent);
                    }
                }
            },
            || {},
        )
        .await
        .map_err(|_| {
            IpcError::new(
                ErrorKind::NetworkUnavailable,
                "Could not download or verify the update. Nothing was installed.",
            )
        })?;

    tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|e| IpcError::internal(&e))?
        .map_err(|_| {
            IpcError::new(
                ErrorKind::Internal,
                "Could not install the update. Check that the app is in a writable location.",
            )
        })?;
    app.request_restart();
    Ok(())
}
