// SPDX-License-Identifier: MIT OR Apache-2.0
//! Adult visibility is a grant for the current foreground session, never a preference.
use crate::{search::SearchState, settings::SettingsState};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{Emitter as _, Manager as _, State};

/// Even generations are locked. A manual lock or reload invalidates pending prompts too.
#[derive(Default)]
pub(crate) struct Access(AtomicU64);

impl Access {
    fn generation(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    pub(crate) fn unlocked(&self) -> bool {
        self.generation() & 1 == 1
    }
    fn finish(&self, generation: u64, result: i32) -> &'static str {
        match result {
            1 if generation & 1 == 0
                && self
                    .0
                    .compare_exchange(
                        generation,
                        generation.wrapping_add(1),
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    )
                    .is_ok() =>
            {
                "unlocked"
            }
            -1 => "unavailable",
            -2 => "lockedOut",
            -3 => "failed",
            _ => "cancelled",
        }
    }
    fn lock(&self) {
        let _ = self
            .0
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                Some((n | 1).wrapping_add(1))
            });
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn authenticate(_window: &tauri::WebviewWindow) -> i32 {
    unsafe extern "C" {
        fn drift_touch_id() -> std::ffi::c_int;
    }
    // SAFETY: linked from touch_id.m; takes no arguments, owns all
    // objects in an autorelease pool and returns only a scalar status.
    unsafe { drift_touch_id() }
}
#[cfg(windows)]
#[allow(unsafe_code)]
fn authenticate(window: &tauri::WebviewWindow) -> i32 {
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult as Verification, UserConsentVerifier,
    };
    use windows::Win32::System::WinRT::{
        IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
    };
    use windows_future::IAsyncOperation;

    let Ok(hwnd) = window.hwnd() else { return -1 };
    // SAFETY: called on one blocking thread. Balance each successful initialization
    // (including S_FALSE) on that thread, after the WinRT objects have been released.
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        return -1;
    }
    let result = (|| -> windows_core::Result<Verification> {
        let verifier = windows_core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        // SAFETY: the owning Tauri window is borrowed until the native prompt completes.
        // Neither a window handle nor a verification result comes from the webview.
        let request: IAsyncOperation<Verification> = unsafe {
            verifier.RequestVerificationForWindowAsync(
                hwnd,
                &windows_core::HSTRING::from("Unlock Adult Content in DeepCut"),
            )?
        };
        request.join()
    })();
    // SAFETY: matches the successful RoInitialize above.
    unsafe { RoUninitialize() };
    match result {
        Ok(Verification::Verified) => 1,
        Ok(Verification::Canceled) => 0,
        Ok(Verification::RetriesExhausted) => -2,
        Ok(Verification::DeviceBusy) => -3,
        _ => -1,
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn authenticate(_window: &tauri::WebviewWindow) -> i32 {
    -1
}

#[tauri::command]
pub(crate) async fn unlock_adult_content(
    window: tauri::WebviewWindow,
    settings: State<'_, SettingsState>,
) -> Result<&'static str, ()> {
    let generation = settings.access.generation();
    if generation & 1 != 0 {
        return Ok("unlocked");
    }
    let result = tokio::task::spawn_blocking(move || authenticate(&window))
        .await
        .unwrap_or(-1);
    Ok(settings.access.finish(generation, result))
}

pub(crate) fn relock<R: tauri::Runtime>(app: &tauri::AppHandle<R>, force: bool) {
    let Some(settings) = app.try_state::<SettingsState>() else {
        return;
    };
    // The native authentication prompt may itself take focus before its reply.
    if !force && !settings.access.unlocked() {
        return;
    }
    settings.access.lock();
    if let Some(search) = app.try_state::<SearchState>() {
        search.cancel();
    }
    let _ = app.emit("adult-content-locked", ());
}

#[tauri::command]
pub(crate) fn lock_adult_content(app: tauri::AppHandle) {
    relock(&app, true);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_success_in_the_current_session_unlocks() {
        let access = Access::default();
        for result in [0, -1, -2, -3, 2] {
            access.finish(access.generation(), result);
            assert!(!access.unlocked());
        }
        let stale = access.generation();
        access.lock();
        access.finish(stale, 1);
        assert!(!access.unlocked());
        assert_eq!(access.finish(access.generation(), 1), "unlocked");
        assert!(access.unlocked());
        access.lock();
        assert!(!access.unlocked());
    }
}
