// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::config::HotkeyBinding;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_QUIT, WM_USER,
};

const HOTKEY_ID: i32 = 0x4441; // 'DA' — Daphne Karıştırıcı kısayolu

/// Win32 `RegisterHotKey` + bloklayıcı `GetMessageW` tabanlı özelleştirilebilir global kısayol yöneticisi.
/// Bekleme sırasında polling/timer kullanmaz (%0 CPU).
pub struct GlobalHotkeyManager {
    on_trigger: Arc<dyn Fn() + Send + Sync + 'static>,
    binding: HotkeyBinding,
    enabled: bool,
    thread_id: Option<u32>,
    worker: Option<JoinHandle<()>>,
    registration_failed: bool,
}

impl GlobalHotkeyManager {
    /// Yöneticiyi oluşturur; `enabled == true` ise verilen kısayolu hemen kaydeder.
    pub fn new<F>(enabled: bool, binding: HotkeyBinding, on_trigger: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        let mut mgr = Self {
            on_trigger: Arc::new(on_trigger),
            binding,
            enabled: false,
            thread_id: None,
            worker: None,
            registration_failed: false,
        };
        if enabled {
            mgr.set_enabled(true);
        }
        mgr
    }

    /// Kısayolu yeniden başlatma gerektirmeden anında etkinleştirir veya devre dışı bırakır.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if enabled {
            if self.worker.is_some() {
                return;
            }
            self.start();
        } else {
            self.stop_worker();
        }
    }

    /// Kısayol kombinasyonunu canlı olarak değiştirir; etkinse anında eskiyi kaldırıp yenisini kaydeder.
    pub fn set_binding(&mut self, binding: HotkeyBinding) {
        if self.binding == binding && (!self.enabled || self.worker.is_some()) {
            return;
        }
        self.binding = binding;
        if self.enabled {
            self.stop_worker();
            self.start();
        } else {
            self.registration_failed = false;
        }
    }

    /// Başka bir uygulama tarafından seçili kısayol tutulduğu için kayıt başarısız olduysa `true`.
    pub fn has_conflict(&self) -> bool {
        self.registration_failed
    }

    fn start(&mut self) {
        self.registration_failed = false;
        if !self.binding.is_valid() {
            self.registration_failed = true;
            return;
        }

        let binding = self.binding;
        let on_trigger = Arc::clone(&self.on_trigger);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<u32, ()>>(1);

        let Ok(handle) = thread::Builder::new()
            .name("daphne-hotkey".into())
            .spawn(move || unsafe {
                // Mesaj kuyruğunun PostThreadMessageW çağrılmadan önce kesin oluşmasını sağla.
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(
                    &mut init_msg,
                    HWND::default(),
                    WM_USER,
                    WM_USER,
                    PM_NOREMOVE,
                );

                let tid = GetCurrentThreadId();
                let modifiers = HOT_KEY_MODIFIERS(binding.modifiers) | MOD_NOREPEAT;
                if RegisterHotKey(HWND::default(), HOTKEY_ID, modifiers, binding.vk).is_err() {
                    let _ = ready_tx.send(Err(()));
                    return;
                }

                let _ = ready_tx.send(Ok(tid));

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                    if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_ID {
                        on_trigger();
                    }
                }

                let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID);
            })
        else {
            self.registration_failed = true;
            return;
        };

        match ready_rx.recv() {
            Ok(Ok(tid)) => {
                self.thread_id = Some(tid);
                self.worker = Some(handle);
                self.registration_failed = false;
            }
            _ => {
                let _ = handle.join();
                self.thread_id = None;
                self.worker = None;
                self.registration_failed = true;
            }
        }
    }

    fn stop_worker(&mut self) {
        if let Some(tid) = self.thread_id.take() {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.registration_failed = false;
    }

    /// Kayıtlı kısayolu kaldırır ve dinleyici thread'i `WM_QUIT` ile temizce sonlandırır.
    pub fn stop(&mut self) {
        self.enabled = false;
        self.stop_worker();
    }
}

impl Drop for GlobalHotkeyManager {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{HOTKEY_MOD_ALT, HOTKEY_MOD_CONTROL};

    #[test]
    fn hotkey_register_conflict_and_clean_unregister() {
        let binding_a = HotkeyBinding::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_ALT, 0x7A); // Ctrl+Alt+F11
        let binding_b = HotkeyBinding::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_ALT, 0x7B); // Ctrl+Alt+F12

        let mut first = GlobalHotkeyManager::new(true, binding_a, || {});
        if first.has_conflict() {
            first.stop();
            return;
        }

        // Aynı kısayola ikinci kayıt çakışma olarak yakalanmalı ve çökmemeli.
        let mut second = GlobalHotkeyManager::new(true, binding_a, || {});
        assert!(second.has_conflict());
        second.stop();

        // Canlı yeniden kayıt (set_binding) eskiyi bırakıp yenisini sorunsuz kaydetmeli.
        first.set_binding(binding_b);
        assert!(!first.has_conflict());

        // Eski kısayol artık serbest olduğu için ikinci örnek alabilmeli.
        let mut third = GlobalHotkeyManager::new(true, binding_a, || {});
        assert!(!third.has_conflict());
        third.stop();

        first.stop();
    }
}
