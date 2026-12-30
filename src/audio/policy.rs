// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use anyhow::{anyhow, Result};
use std::ffi::c_void;
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Media::Audio::{eConsole, eMultimedia, eRender, EDataFlow, ERole};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::WinRT::RoGetActivationFactory;

// Windows IPolicyConfig (Varsayılan sistem çıkış / giriş cihazını değiştirmek için)
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

// Windows 10/11 IAudioPolicyConfigFactory (Uygulama bazlı cihaz yönlendirme — EarTrumpet / Ayarlar)
const IID_AUDIO_POLICY_CONFIG_21H2: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
const IID_AUDIO_POLICY_CONFIG_DOWNLEVEL: GUID =
    GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258);

// MMDEVAPI SWD arayüz GUID'leri
const DEVINTERFACE_AUDIO_RENDER: &str = "{e6327cad-dcec-4949-ae8a-991e976a79d2}";
const DEVINTERFACE_AUDIO_CAPTURE: &str = "{2eef81be-33fa-4800-9670-1cd474972c3f}";

#[repr(C)]
struct IUnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IPolicyConfigVtbl {
    base: IUnknownVtbl,
    _slots_3_to_12: [*const c_void; 10],
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
}

#[repr(C)]
struct IAudioPolicyConfigFactoryVtbl {
    // IUnknown (0..2) + IInspectable (3..5) + 19 dahili metod (6..24) = 25 slot
    base: IUnknownVtbl,
    _slots_3_to_24: [*const c_void; 22],
    // Slot 25: SetPersistedDefaultAudioEndpoint(processId, flow, role, deviceId)
    set_persisted_default_audio_endpoint:
        unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut c_void) -> HRESULT,
    // Slot 26: GetPersistedDefaultAudioEndpoint(processId, flow, role, *mut deviceId)
    get_persisted_default_audio_endpoint:
        unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut *mut c_void) -> HRESULT,
}

/// Windows'un genel varsayılan çıkış veya giriş cihazını (`eConsole` ve `eMultimedia`) değiştirir.
pub fn set_system_default_endpoint(device_id: &str) -> Result<()> {
    let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let raw_unk: windows::core::IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
            .map_err(|e| anyhow!("PolicyConfigClient oluşturulamadı: {e}"))?;

        let mut policy_ptr: *mut c_void = std::ptr::null_mut();
        let qi_hr = windows::core::Interface::query(&raw_unk, &IID_IPOLICY_CONFIG, &mut policy_ptr);
        if qi_hr.is_err() || policy_ptr.is_null() {
            return Err(anyhow!("IPolicyConfig arayüzü alınamadı: {qi_hr:?}"));
        }

        let vtbl = *(policy_ptr as *const *const IPolicyConfigVtbl);
        let hr_console = ((*vtbl).set_default_endpoint)(policy_ptr, PCWSTR(wide.as_ptr()), eConsole);
        let hr_media =
            ((*vtbl).set_default_endpoint)(policy_ptr, PCWSTR(wide.as_ptr()), eMultimedia);

        ((*vtbl).base.release)(policy_ptr);

        if hr_console.is_err() && hr_media.is_err() {
            return Err(anyhow!(
                "Varsayılan cihaz değiştirilemedi (console={hr_console:?}, media={hr_media:?})"
            ));
        }
    }
    Ok(())
}

/// Endpoint ID'yi Windows 10/11 `IAudioPolicyConfigFactory`'nin beklediği SWD yoluna çevirir.
pub fn format_swd_device_id(endpoint_id: &str, flow: EDataFlow) -> String {
    let iface = if flow == eRender {
        DEVINTERFACE_AUDIO_RENDER
    } else {
        DEVINTERFACE_AUDIO_CAPTURE
    };
    format!("\\\\?\\SWD#MMDEVAPI#{endpoint_id}#{iface}")
}

/// `GetPersistedDefaultAudioEndpoint` çıktısındaki SWD yolundan MMDevice Endpoint ID'sini çıkarır.
pub fn parse_endpoint_id_from_swd(swd: &str) -> Option<String> {
    let trimmed = swd.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Örn: \\?\SWD#MMDEVAPI#{0.0.0.00000000}.{guid}#{e6327cad-...}
    let parts: Vec<&str> = trimmed.split('#').collect();
    if parts.len() >= 3 && !parts[2].is_empty() {
        Some(parts[2].to_string())
    } else {
        None
    }
}

/// Windows 10/11 uygulama bazlı çıkış/giriş cihazı yönlendiricisi (`IAudioPolicyConfigFactory`).
pub struct AppAudioPolicy {
    ptr: *mut c_void,
}

impl AppAudioPolicy {
    /// Önce Windows 11 / Win10 21H2+ IID'sini, ardından eski Win10 IID'sini dener.
    /// Desteklenmeyen sistemlerde çökmeden `None` döner.
    pub fn try_new() -> Option<Self> {
        let class_name = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        unsafe {
            let unk: windows::core::IUnknown = RoGetActivationFactory(&class_name).ok()?;
            for iid in [IID_AUDIO_POLICY_CONFIG_21H2, IID_AUDIO_POLICY_CONFIG_DOWNLEVEL] {
                let mut factory: *mut c_void = std::ptr::null_mut();
                if windows::core::Interface::query(&unk, &iid, &mut factory).is_ok()
                    && !factory.is_null()
                {
                    return Some(Self { ptr: factory });
                }
            }
        }
        None
    }

    /// Belirli bir süreç (PID) için kalıcı çıkış veya giriş cihazı atar (`None` = Varsayılan).
    pub fn set_app_endpoint(&self, pid: u32, flow: EDataFlow, endpoint_id: Option<&str>) -> bool {
        if self.ptr.is_null() || pid == 0 {
            return false;
        }
        let hstr = match endpoint_id {
            Some(id) if !id.is_empty() => HSTRING::from(format_swd_device_id(id, flow)),
            _ => HSTRING::new(),
        };
        unsafe {
            let vtbl = *(self.ptr as *const *const IAudioPolicyConfigFactoryVtbl);
            // HSTRING'in iç raw pointer'ını kopyalamadan ABI'ye aktar
            let raw_hstr: *mut c_void = std::mem::transmute_copy(&hstr);
            let hr1 = ((*vtbl).set_persisted_default_audio_endpoint)(
                self.ptr, pid, flow, eConsole, raw_hstr,
            );
            let hr2 = ((*vtbl).set_persisted_default_audio_endpoint)(
                self.ptr,
                pid,
                flow,
                eMultimedia,
                raw_hstr,
            );
            hr1.is_ok() || hr2.is_ok()
        }
    }

    /// Belirli bir süreç (PID) için Windows'ta kayıtlı özel çıkış/giriş cihazını okur (`None` = Varsayılan).
    pub fn get_app_endpoint(&self, pid: u32, flow: EDataFlow) -> Option<String> {
        if self.ptr.is_null() || pid == 0 {
            return None;
        }
        unsafe {
            let vtbl = *(self.ptr as *const *const IAudioPolicyConfigFactoryVtbl);
            let mut raw_out: *mut c_void = std::ptr::null_mut();
            let hr = ((*vtbl).get_persisted_default_audio_endpoint)(
                self.ptr,
                pid,
                flow,
                eConsole,
                &mut raw_out,
            );
            if hr.is_err() || raw_out.is_null() {
                return None;
            }
            // Dönen HSTRING sahipliğini devral (Drop sırasında WindowsDeleteString çağrılır).
            let hstr: HSTRING = std::mem::transmute(raw_out);
            let text = hstr.to_string_lossy();
            parse_endpoint_id_from_swd(&text)
        }
    }
}

impl Drop for AppAudioPolicy {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe {
                let vtbl = *(self.ptr as *const *const IUnknownVtbl);
                ((*vtbl).release)(self.ptr);
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::devices::ComGuard;
    use windows::Win32::Media::Audio::eCapture;

    #[test]
    fn test_swd_device_id_roundtrip() {
        let ep = "{0.0.0.00000000}.{12345678-1234-1234-1234-1234567890ab}";
        let swd_out = format_swd_device_id(ep, eRender);
        assert!(swd_out.contains(DEVINTERFACE_AUDIO_RENDER));
        assert_eq!(parse_endpoint_id_from_swd(&swd_out).as_deref(), Some(ep));

        let swd_in = format_swd_device_id(ep, eCapture);
        assert!(swd_in.contains(DEVINTERFACE_AUDIO_CAPTURE));
        assert_eq!(parse_endpoint_id_from_swd(&swd_in).as_deref(), Some(ep));
        assert_eq!(parse_endpoint_id_from_swd(""), None);
    }

    #[test]
    fn test_audio_policy_factory_initialization() {
        let _com = ComGuard::init_multithreaded().expect("COM init should succeed");
        let policy = AppAudioPolicy::try_new();
        assert!(
            policy.is_some(),
            "Windows 10/11 üzerinde IAudioPolicyConfigFactory alınabilmelidir"
        );
        if let Some(p) = policy {
            // Mevcut test süreci için okuma çağrısı çökmeden çalışmalı (None veya kayıtlı cihaz).
            let _ = p.get_app_endpoint(std::process::id(), eRender);
        }
    }
}
