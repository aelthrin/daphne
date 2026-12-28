// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

const MUTEX_NAME: &str = "Local\\Daphne_AudioRouter_SingleInstance";
const SHOW_EVENT_NAME: &str = "Local\\Daphne_AudioRouter_ShowEvent";

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Windows Named Mutex + Named Event tabanlı tek örnek (Single Instance) koruyucusu.
pub struct SingleInstanceGuard {
    mutex_raw: isize,
    event_raw: isize,
    stop_flag: Arc<AtomicBool>,
    waiter_thread: Option<JoinHandle<()>>,
}

impl SingleInstanceGuard {
    /// Tek örnek kilidini almaya çalışır.
    /// Eğer çalışan bir `daphne.exe` zaten varsa, mevcut örneğe pencereyi öne getirme
    /// sinyali gönderir ve `None` döner.
    pub fn acquire() -> Option<Self> {
        let mutex_wide = to_wide(MUTEX_NAME);
        let event_wide = to_wide(SHOW_EVENT_NAME);

        unsafe {
            let Ok(mutex) = CreateMutexW(None, false, PCWSTR(mutex_wide.as_ptr())) else {
                // Mutex oluşturulamadıysa güvenli şekilde başlatmaya devam et.
                return Some(Self {
                    mutex_raw: 0,
                    event_raw: 0,
                    stop_flag: Arc::new(AtomicBool::new(false)),
                    waiter_thread: None,
                });
            };

            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(mutex);
                // Mevcut örneğin odak (foreground) alabilmesi için izin ver.
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                if let Ok(ev) =
                    OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(event_wide.as_ptr()))
                {
                    let _ = SetEvent(ev);
                    let _ = CloseHandle(ev);
                }
                return None;
            }

            // İlk (aktif) örnek: auto-reset Named Event oluştur.
            let event_raw = CreateEventW(None, false, false, PCWSTR(event_wide.as_ptr()))
                .map(|h| h.0 as isize)
                .unwrap_or(0);

            Some(Self {
                mutex_raw: mutex.0 as isize,
                event_raw,
                stop_flag: Arc::new(AtomicBool::new(false)),
                waiter_thread: None,
            })
        }
    }

    /// İkinci örnekten gelecek uyandırma sinyalini %0 CPU ile bloklayarak (`INFINITE`) dinler.
    pub fn start_show_listener<F>(&mut self, on_show: F)
    where
        F: Fn() + Send + 'static,
    {
        if self.event_raw == 0 || self.waiter_thread.is_some() {
            return;
        }
        let event_raw = self.event_raw;
        let stop = Arc::clone(&self.stop_flag);

        let handle = thread::Builder::new()
            .name("daphne-single-instance".into())
            .spawn(move || unsafe {
                let ev = HANDLE(event_raw as *mut _);
                while WaitForSingleObject(ev, INFINITE) == WAIT_OBJECT_0 {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    on_show();
                }
            })
            .ok();

        self.waiter_thread = handle;
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        unsafe {
            if self.event_raw != 0 {
                let ev = HANDLE(self.event_raw as *mut _);
                let _ = SetEvent(ev);
                if let Some(handle) = self.waiter_thread.take() {
                    let _ = handle.join();
                }
                let _ = CloseHandle(ev);
                self.event_raw = 0;
            }
            if self.mutex_raw != 0 {
                let _ = CloseHandle(HANDLE(self.mutex_raw as *mut _));
                self.mutex_raw = 0;
            }
        }
    }
}
