// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::audio::AudioDeviceInfo;
use anyhow::{Context, Result};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, EDataFlow, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};

/// RAII COM yaşam döngüsü koruyucusu.
pub struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub fn init_multithreaded() -> Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            // Thread üzerinde COM zaten farklı modda başlatılmış; güvenle devam et.
            Ok(Self {
                should_uninit: false,
            })
        } else {
            hr.ok().context("COM başlatılamadı")?;
            Ok(Self {
                should_uninit: false,
            })
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

pub fn create_enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .context("MMDeviceEnumerator oluşturulamadı")
    }
}

pub fn get_device_id(device: &IMMDevice) -> Result<String> {
    unsafe {
        let pwstr: PWSTR = device.GetId().context("Cihaz ID alınamadı")?;
        let id = pwstr.to_string().unwrap_or_default();
        CoTaskMemFree(Some(pwstr.0 as *const _));
        Ok(id)
    }
}

pub fn get_device_friendly_name(device: &IMMDevice) -> String {
    unsafe {
        let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
            return "Bilinmeyen Ses Cihazı".to_string();
        };
        let Ok(prop) = store.GetValue(&PKEY_Device_FriendlyName) else {
            return "Bilinmeyen Ses Cihazı".to_string();
        };
        let name = prop.to_string();
        let trimmed = name.trim_matches('\0').trim();
        if trimmed.is_empty() {
            "Bilinmeyen Ses Cihazı".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

pub fn get_device_by_id(
    enumerator: &IMMDeviceEnumerator,
    device_id: Option<&str>,
) -> Result<IMMDevice> {
    unsafe {
        match device_id {
            Some(id) => {
                let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
                enumerator
                    .GetDevice(PCWSTR(wide.as_ptr()))
                    .with_context(|| format!("Ses cihazı bulunamadı: {id}"))
            }
            None => enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .context("Varsayılan Windows ses çıkış cihazı bulunamadı"),
        }
    }
}

/// Belirtilen akış yönündeki (`eRender` veya `eCapture`) tüm aktif Windows ses cihazlarını listeler.
pub fn list_devices_by_flow(flow: EDataFlow) -> Result<Vec<AudioDeviceInfo>> {
    let _com = ComGuard::init_multithreaded()?;
    let enumerator = create_enumerator()?;

    let default_id = unsafe {
        enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .and_then(|dev| get_device_id(&dev).ok())
    };

    let collection = unsafe {
        enumerator
            .EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
            .context("Ses cihazları listelenemedi")?
    };

    let count = unsafe { collection.GetCount().unwrap_or(0) };
    let mut devices = Vec::with_capacity(count as usize);

    for i in 0..count {
        if let Ok(device) = unsafe { collection.Item(i) } {
            if let Ok(id) = get_device_id(&device) {
                let name = get_device_friendly_name(&device);
                let is_default = default_id.as_deref() == Some(id.as_str());
                devices.push(AudioDeviceInfo {
                    id,
                    name,
                    is_default,
                });
            }
        }
    }

    devices.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(devices)
}

/// Sistemdeki tüm aktif ses çıkış (oynatma) cihazlarını listeler (varsayılan cihaz en üstte).
pub fn list_output_devices() -> Result<Vec<AudioDeviceInfo>> {
    list_devices_by_flow(eRender)
}

/// Sistemdeki tüm aktif ses giriş (mikrofon/kayıt) cihazlarını listeler (varsayılan cihaz en üstte).
pub fn list_input_devices() -> Result<Vec<AudioDeviceInfo>> {
    list_devices_by_flow(eCapture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_windows_output_devices() {
        let devices = list_output_devices().expect("WASAPI device enumeration should succeed");
        for d in &devices {
            assert!(!d.id.is_empty());
            assert!(!d.name.is_empty());
        }
    }
}
