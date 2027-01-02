// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::audio::devices::{
    create_enumerator, get_device_id, list_input_devices, list_output_devices, ComGuard,
};
use crate::audio::policy::{set_system_default_endpoint, AppAudioPolicy};
use crate::audio::AudioDeviceInfo;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::{implement, Interface, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, S_OK};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
    IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, AudioSessionDisconnectReason, AudioSessionState,
    AudioSessionStateExpired, EDataFlow, ERole, IAudioSessionControl, IAudioSessionControl2,
    IAudioSessionEvents, IAudioSessionEvents_Impl, IAudioSessionManager2,
    IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, ISimpleAudioVolume,
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Gerçek DPI boyutlarıyla önbelleklenmiş RGBA uygulama ikonu.
#[derive(Debug, Clone)]
pub struct MixerIcon {
    pub width: usize,
    pub height: usize,
    pub rgba: Arc<Vec<u8>>,
}

/// Sistem genel ses ve varsayılan giriş/çıkış cihazı durumu.
#[derive(Debug, Clone, Default)]
pub struct SystemAudioState {
    pub master_volume: f32,
    pub master_muted: bool,
    pub output_devices: Vec<AudioDeviceInfo>,
    pub default_output_id: Option<String>,
    pub input_devices: Vec<AudioDeviceInfo>,
    pub default_input_id: Option<String>,
    pub per_app_routing_supported: bool,
}

/// UI tarafında gösterilen tek bir uygulama / sistem ses oturumu grubu.
#[derive(Debug, Clone)]
pub struct MixerSessionInfo {
    /// Grup anahtarı (`"__system_sounds__"` veya küçük harfli exe/pid anahtarı).
    pub key: String,
    /// Kullanıcıya gösterilen uygulama adı (Sistem Sesleri için i18n kullanılır).
    pub display_name: String,
    pub is_system_sounds: bool,
    /// 0.0..=1.0 arası Windows oturum ses düzeyi.
    pub volume: f32,
    pub muted: bool,
    /// Uygulama o anda aktif ses çıkışı üretiyorsa `true`.
    pub is_playing: bool,
    /// Bu uygulamaya atanmış özel çıkış cihazı (`None` = Varsayılan).
    pub output_device_id: Option<String>,
    /// Bu uygulamaya atanmış özel giriş cihazı (`None` = Varsayılan).
    pub input_device_id: Option<String>,
    /// Önbelleklenmiş tam boyutlu RGBA uygulama ikonu (varsa).
    pub icon: Option<MixerIcon>,
}

enum MixerCommand {
    SetVolume { key: String, volume: f32 },
    SetMute { key: String, muted: bool },
    SetMasterVolume(f32),
    SetMasterMute(bool),
    SetDefaultOutput(String),
    SetDefaultInput(String),
    SetAppDevice {
        key: String,
        flow: EDataFlow,
        device_id: Option<String>,
    },
    MasterVolumeChanged { volume: f32, muted: bool },
    RefreshAll,
    RefreshSessions,
    Wake,
    Shutdown,
}

/// Event-driven WASAPI Ses Düzeyi Karıştırıcısı ve Sistem Cihazı Yönetim Servisi.
/// Kendi hafif COM worker thread'inde çalışır ve bekleme sırasında %0 CPU kullanır.
pub struct MixerService {
    sessions: Arc<RwLock<Vec<MixerSessionInfo>>>,
    system: Arc<RwLock<SystemAudioState>>,
    tx: Sender<MixerCommand>,
    worker: Option<JoinHandle<()>>,
}

impl MixerService {
    pub fn new(egui_ctx: eframe::egui::Context, mixer_ui_active: Arc<AtomicBool>) -> Self {
        let sessions = Arc::new(RwLock::new(Vec::new()));
        let system = Arc::new(RwLock::new(SystemAudioState::default()));
        let (tx, rx) = mpsc::channel::<MixerCommand>();

        let sessions_clone = Arc::clone(&sessions);
        let system_clone = Arc::clone(&system);
        let tx_clone = tx.clone();

        let worker = thread::Builder::new()
            .name("daphne-mixer".into())
            .spawn(move || {
                run_mixer_worker(
                    rx,
                    tx_clone,
                    sessions_clone,
                    system_clone,
                    egui_ctx,
                    mixer_ui_active,
                );
            })
            .ok();

        Self {
            sessions,
            system,
            tx,
            worker,
        }
    }

    pub fn sessions(&self) -> Vec<MixerSessionInfo> {
        self.sessions
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn system_state(&self) -> SystemAudioState {
        self.system
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_master_volume(&self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        if let Ok(mut sys) = self.system.write() {
            sys.master_volume = clamped;
        }
        let _ = self.tx.send(MixerCommand::SetMasterVolume(clamped));
    }

    pub fn set_master_mute(&self, muted: bool) {
        if let Ok(mut sys) = self.system.write() {
            sys.master_muted = muted;
        }
        let _ = self.tx.send(MixerCommand::SetMasterMute(muted));
    }

    pub fn set_default_output(&self, device_id: String) {
        if let Ok(mut sys) = self.system.write() {
            sys.default_output_id = Some(device_id.clone());
        }
        let _ = self.tx.send(MixerCommand::SetDefaultOutput(device_id));
    }

    pub fn set_default_input(&self, device_id: String) {
        if let Ok(mut sys) = self.system.write() {
            sys.default_input_id = Some(device_id.clone());
        }
        let _ = self.tx.send(MixerCommand::SetDefaultInput(device_id));
    }

    pub fn set_volume(&self, key: &str, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        if let Ok(mut list) = self.sessions.write() {
            if let Some(item) = list.iter_mut().find(|s| s.key == key) {
                item.volume = clamped;
            }
        }
        let _ = self.tx.send(MixerCommand::SetVolume {
            key: key.to_string(),
            volume: clamped,
        });
    }

    pub fn set_mute(&self, key: &str, muted: bool) {
        if let Ok(mut list) = self.sessions.write() {
            if let Some(item) = list.iter_mut().find(|s| s.key == key) {
                item.muted = muted;
            }
        }
        let _ = self.tx.send(MixerCommand::SetMute {
            key: key.to_string(),
            muted,
        });
    }

    pub fn set_app_output_device(&self, key: &str, device_id: Option<String>) {
        if let Ok(mut list) = self.sessions.write() {
            if let Some(item) = list.iter_mut().find(|s| s.key == key) {
                item.output_device_id = device_id.clone();
            }
        }
        let _ = self.tx.send(MixerCommand::SetAppDevice {
            key: key.to_string(),
            flow: eRender,
            device_id,
        });
    }

    pub fn set_app_input_device(&self, key: &str, device_id: Option<String>) {
        if let Ok(mut list) = self.sessions.write() {
            if let Some(item) = list.iter_mut().find(|s| s.key == key) {
                item.input_device_id = device_id.clone();
            }
        }
        let _ = self.tx.send(MixerCommand::SetAppDevice {
            key: key.to_string(),
            flow: eCapture,
            device_id,
        });
    }

    pub fn refresh(&self) {
        let _ = self.tx.send(MixerCommand::RefreshAll);
    }

    /// Karıştırıcı sekmesi açıldığında bloklu bekleyen worker'ı uyandırır.
    pub fn wake(&self) {
        let _ = self.tx.send(MixerCommand::Wake);
    }
}

impl Drop for MixerService {
    fn drop(&mut self) {
        let _ = self.tx.send(MixerCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

// ----------------------------------------------------------------------------
// COM Olay Dinleyicileri (Event-Driven, Polling Yok)
// ----------------------------------------------------------------------------

#[implement(IAudioEndpointVolumeCallback)]
struct EndpointVolumeCallback {
    tx: Sender<MixerCommand>,
}

impl IAudioEndpointVolumeCallback_Impl for EndpointVolumeCallback_Impl {
    fn OnNotify(
        &self,
        pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA,
    ) -> windows::core::Result<()> {
        if !pnotify.is_null() {
            let data = unsafe { &*pnotify };
            let _ = self.tx.send(MixerCommand::MasterVolumeChanged {
                volume: data.fMasterVolume.clamp(0.0, 1.0),
                muted: data.bMuted.as_bool(),
            });
        }
        Ok(())
    }
}

#[implement(IAudioSessionNotification)]
struct SessionNotificationHandler {
    tx: Sender<MixerCommand>,
}

impl IAudioSessionNotification_Impl for SessionNotificationHandler_Impl {
    fn OnSessionCreated(
        &self,
        _newsession: Option<&IAudioSessionControl>,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshSessions);
        Ok(())
    }
}

#[implement(IAudioSessionEvents)]
struct SessionEventHandler {
    tx: Sender<MixerCommand>,
}

impl IAudioSessionEvents_Impl for SessionEventHandler_Impl {
    fn OnDisplayNameChanged(
        &self,
        _newdisplayname: &PCWSTR,
        _eventcontext: *const GUID,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshSessions);
        Ok(())
    }

    fn OnIconPathChanged(
        &self,
        _newiconpath: &PCWSTR,
        _eventcontext: *const GUID,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshSessions);
        Ok(())
    }

    fn OnSimpleVolumeChanged(
        &self,
        _newvolume: f32,
        _newmute: BOOL,
        _eventcontext: *const GUID,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshSessions);
        Ok(())
    }

    fn OnChannelVolumeChanged(
        &self,
        _channelcount: u32,
        _newchannelvolumearray: *const f32,
        _changedchannel: u32,
        _eventcontext: *const GUID,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnGroupingParamChanged(
        &self,
        _newgroupingparam: *const GUID,
        _eventcontext: *const GUID,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnStateChanged(&self, _newstate: AudioSessionState) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshSessions);
        Ok(())
    }

    fn OnSessionDisconnected(
        &self,
        _disconnectreason: AudioSessionDisconnectReason,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshSessions);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceNotificationHandler {
    tx: Sender<MixerCommand>,
}

impl IMMNotificationClient_Impl for DeviceNotificationHandler_Impl {
    fn OnDeviceStateChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshAll);
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshAll);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.tx.send(MixerCommand::RefreshAll);
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows::core::Result<()> {
        if (flow == eRender || flow == eCapture) && role == eConsole {
            let _ = self.tx.send(MixerCommand::RefreshAll);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

// ----------------------------------------------------------------------------
// Worker Thread Durumu: Çoklu Cihaz Oturum Taraması + Sistem Sesi + Politika
// ----------------------------------------------------------------------------

struct AttachedManager {
    device_id: String,
    is_default: bool,
    manager: IAudioSessionManager2,
    notif: IAudioSessionNotification,
}

struct TrackedSession {
    group_key: String,
    pid: u32,
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
    events: IAudioSessionEvents,
}

struct MixerWorkerState {
    enumerator: IMMDeviceEnumerator,
    device_notif: IMMNotificationClient,
    policy: Option<AppAudioPolicy>,
    endpoint_volume: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
    managers: Vec<AttachedManager>,
    tracked: Vec<TrackedSession>,
    last_peak_at: HashMap<String, Instant>,
    icon_cache: HashMap<String, Option<MixerIcon>>,
    tx: Sender<MixerCommand>,
    shared_sessions: Arc<RwLock<Vec<MixerSessionInfo>>>,
    shared_system: Arc<RwLock<SystemAudioState>>,
    egui_ctx: eframe::egui::Context,
    mixer_ui_active: Arc<AtomicBool>,
}

impl MixerWorkerState {
    fn notify_ui_if_active(&self) {
        if self.mixer_ui_active.load(Ordering::Relaxed) {
            self.egui_ctx.request_repaint();
        }
    }

    fn detach_endpoint_volume(&mut self) {
        if let Some((vol, cb)) = self.endpoint_volume.take() {
            unsafe {
                let _ = vol.UnregisterControlChangeNotify(&cb);
            }
        }
    }

    fn detach_sessions(&mut self) {
        for item in self.tracked.drain(..) {
            unsafe {
                let _ = item.control.UnregisterAudioSessionNotification(&item.events);
            }
        }
    }

    fn detach_managers(&mut self) {
        self.detach_sessions();
        for m in self.managers.drain(..) {
            unsafe {
                let _ = m.manager.UnregisterSessionNotification(&m.notif);
            }
        }
    }

    /// Tüm sistem cihazlarını, genel ses düzeyini ve tüm aktif çıkış cihazlarındaki
    /// oturum yöneticilerini yeniden bağlar.
    fn rebuild_all(&mut self) {
        self.detach_endpoint_volume();
        self.detach_managers();

        let output_devices = list_output_devices().unwrap_or_default();
        let input_devices = list_input_devices().unwrap_or_default();
        let default_output_id = output_devices
            .iter()
            .find(|d| d.is_default)
            .map(|d| d.id.clone());
        let default_input_id = input_devices
            .iter()
            .find(|d| d.is_default)
            .map(|d| d.id.clone());

        let mut master_volume = 1.0f32;
        let mut master_muted = false;

        // Varsayılan çıkış cihazının IAudioEndpointVolume + callback bağlantısı
        if let Ok(def_dev) = unsafe { self.enumerator.GetDefaultAudioEndpoint(eRender, eConsole) } {
            if let Ok(ep_vol) =
                unsafe { def_dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
            {
                master_volume =
                    unsafe { ep_vol.GetMasterVolumeLevelScalar().unwrap_or(1.0) }.clamp(0.0, 1.0);
                master_muted =
                    unsafe { ep_vol.GetMute().map(|b| b.as_bool()).unwrap_or(false) };
                let cb: IAudioEndpointVolumeCallback =
                    EndpointVolumeCallback { tx: self.tx.clone() }.into();
                unsafe {
                    let _ = ep_vol.RegisterControlChangeNotify(&cb);
                }
                self.endpoint_volume = Some((ep_vol, cb));
            }
        }

        // Tüm aktif çıkış cihazlarına IAudioSessionManager2 bağla (başka cihaza yönlendirilen uygulamalar kaybolmaz)
        if let Ok(collection) =
            unsafe { self.enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        {
            let count = unsafe { collection.GetCount().unwrap_or(0) };
            for i in 0..count {
                let Ok(dev) = (unsafe { collection.Item(i) }) else {
                    continue;
                };
                let Ok(dev_id) = get_device_id(&dev) else {
                    continue;
                };
                let Ok(mgr) =
                    (unsafe { dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
                else {
                    continue;
                };
                let notif: IAudioSessionNotification = SessionNotificationHandler {
                    tx: self.tx.clone(),
                }
                .into();
                unsafe {
                    let _ = mgr.RegisterSessionNotification(&notif);
                }
                let is_default = default_output_id.as_deref() == Some(dev_id.as_str());
                self.managers.push(AttachedManager {
                    device_id: dev_id,
                    is_default,
                    manager: mgr,
                    notif,
                });
            }
        }

        if let Ok(mut sys) = self.shared_system.write() {
            sys.master_volume = master_volume;
            sys.master_muted = master_muted;
            sys.output_devices = output_devices;
            sys.default_output_id = default_output_id;
            sys.input_devices = input_devices;
            sys.default_input_id = default_input_id;
            sys.per_app_routing_supported = self.policy.is_some();
        }

        self.enumerate_sessions_across_all_devices();
    }

    /// Bağlı tüm aktif çıkış cihazlarındaki ses oturumlarını tarayıp uygulama bazında gruplar.
    fn enumerate_sessions_across_all_devices(&mut self) {
        self.detach_sessions();

        let mut grouped: HashMap<String, MixerSessionInfo> = HashMap::new();
        let mut group_pids: HashMap<String, Vec<u32>> = HashMap::new();

        // Önce varsayılan cihazı, sonra diğer cihazları tara (varsayılan cihazın Sistem Sesleri öncelikli).
        let mut order: Vec<usize> = (0..self.managers.len()).collect();
        order.sort_by_key(|&idx| !self.managers[idx].is_default);

        for idx in order {
            let is_default_dev = self.managers[idx].is_default;
            let _dev_id = &self.managers[idx].device_id;
            let mgr = self.managers[idx].manager.clone();

            let Ok(enumerator) = (unsafe { mgr.GetSessionEnumerator() }) else {
                continue;
            };
            let count = unsafe { enumerator.GetCount().unwrap_or(0) };

            for i in 0..count {
                let Ok(ctrl) = (unsafe { enumerator.GetSession(i) }) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };

                let state = unsafe { ctrl2.GetState().unwrap_or(AudioSessionStateExpired) };
                if state == AudioSessionStateExpired {
                    continue;
                }

                let Ok(vol_iface) = ctrl2.cast::<ISimpleAudioVolume>() else {
                    continue;
                };

                let is_system_sounds = unsafe { ctrl2.IsSystemSoundsSession() == S_OK };
                // Sistem Sesleri'ni yalnızca varsayılan çıkış cihazından tek kez ekle.
                if is_system_sounds && !is_default_dev {
                    continue;
                }

                let pid = unsafe { ctrl2.GetProcessId().unwrap_or(0) };

                let (group_key, display_name, icon) = if is_system_sounds {
                    (
                        "__system_sounds__".to_string(),
                        "System Sounds".to_string(),
                        None,
                    )
                } else {
                    let exe_path = query_process_exe_path(pid);
                    let session_name = read_session_display_name(&ctrl2);

                    let (key, name) = if let Some(path) = &exe_path {
                        let stem = Path::new(path)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("App");
                        let clean_name =
                            if !session_name.is_empty() && !session_name.starts_with('@') {
                                session_name
                            } else {
                                prettify_exe_name(stem)
                            };
                        (format!("exe:{}", path.to_lowercase()), clean_name)
                    } else {
                        let fallback =
                            if !session_name.is_empty() && !session_name.starts_with('@') {
                                session_name
                            } else {
                                format!("PID {pid}")
                            };
                        (format!("pid:{pid}"), fallback)
                    };

                    let icon = exe_path.as_ref().and_then(|path| {
                        self.icon_cache
                            .entry(path.to_lowercase())
                            .or_insert_with(|| extract_exe_icon(path))
                            .clone()
                    });

                    (key, name, icon)
                };

                let vol = unsafe { vol_iface.GetMasterVolume().unwrap_or(1.0) }.clamp(0.0, 1.0);
                let muted = unsafe { vol_iface.GetMute().map(|b| b.as_bool()).unwrap_or(false) };

                let meter = ctrl2.cast::<IAudioMeterInformation>().ok();
                let current_peak = meter
                    .as_ref()
                    .and_then(|m| unsafe { m.GetPeakValue().ok() })
                    .unwrap_or(0.0);
                let is_playing_now = !muted && current_peak > 0.002;
                if is_playing_now {
                    self.last_peak_at.insert(group_key.clone(), Instant::now());
                }

                let events: IAudioSessionEvents = SessionEventHandler {
                    tx: self.tx.clone(),
                }
                .into();
                unsafe {
                    let _ = ctrl2.RegisterAudioSessionNotification(&events);
                }

                self.tracked.push(TrackedSession {
                    group_key: group_key.clone(),
                    pid,
                    control: ctrl2,
                    volume: vol_iface,
                    meter,
                    events,
                });

                if !is_system_sounds && pid != 0 {
                    group_pids.entry(group_key.clone()).or_default().push(pid);
                }

                grouped.entry(group_key.clone()).or_insert_with(|| {
                    let (out_dev, in_dev) = if !is_system_sounds && pid != 0 {
                        if let Some(policy) = &self.policy {
                            (
                                policy.get_app_endpoint(pid, eRender),
                                policy.get_app_endpoint(pid, eCapture),
                            )
                        } else {
                            (None, None)
                        }
                    } else {
                        (None, None)
                    };

                    MixerSessionInfo {
                        key: group_key,
                        display_name,
                        is_system_sounds,
                        volume: vol,
                        muted,
                        is_playing: is_playing_now,
                        output_device_id: out_dev,
                        input_device_id: in_dev,
                        icon,
                    }
                });
            }
        }

        // Eğer bir gruptaki ilk PID özel cihaz döndürmediyse diğer PID'leri de kontrol et
        if let Some(policy) = &self.policy {
            for (key, pids) in &group_pids {
                if let Some(info) = grouped.get_mut(key) {
                    if info.output_device_id.is_none() {
                        for &pid in pids.iter().skip(1) {
                            if let Some(dev) = policy.get_app_endpoint(pid, eRender) {
                                info.output_device_id = Some(dev);
                                break;
                            }
                        }
                    }
                    if info.input_device_id.is_none() {
                        for &pid in pids.iter().skip(1) {
                            if let Some(dev) = policy.get_app_endpoint(pid, eCapture) {
                                info.input_device_id = Some(dev);
                                break;
                            }
                        }
                    }
                }
            }
        }

        let mut list: Vec<MixerSessionInfo> = grouped.into_values().collect();
        list.sort_by(|a, b| {
            b.is_system_sounds
                .cmp(&a.is_system_sounds)
                .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
        });

        if let Ok(mut guard) = self.shared_sessions.write() {
            *guard = list;
        }
        self.notify_ui_if_active();
    }

    fn apply_master_volume(&self, volume: f32) {
        if let Some((ep_vol, _)) = &self.endpoint_volume {
            unsafe {
                let _ = ep_vol.SetMasterVolumeLevelScalar(volume.clamp(0.0, 1.0), std::ptr::null());
            }
        }
    }

    fn apply_master_mute(&self, muted: bool) {
        if let Some((ep_vol, _)) = &self.endpoint_volume {
            unsafe {
                let _ = ep_vol.SetMute(muted, std::ptr::null());
            }
        }
    }

    fn apply_volume(&self, key: &str, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        for item in &self.tracked {
            if item.group_key == key {
                unsafe {
                    let _ = item.volume.SetMasterVolume(clamped, std::ptr::null());
                }
            }
        }
    }

    fn apply_mute(&self, key: &str, muted: bool) {
        for item in &self.tracked {
            if item.group_key == key {
                unsafe {
                    let _ = item.volume.SetMute(muted, std::ptr::null());
                }
            }
        }
    }

    /// Yalnızca Karıştırıcı sekmesi görünürken çağrılır: her oturumun anlık peak değerini ölçer
    /// ve yalnızca bir uygulamanın `is_playing` durumu değiştiğinde arayüzü uyandırır.
    fn poll_active_meters(&mut self) {
        let now = Instant::now();
        let hold_duration = Duration::from_millis(400);
        let mut active_now: HashSet<String> = HashSet::new();

        for item in &self.tracked {
            if let Some(meter) = &item.meter {
                let peak = unsafe { meter.GetPeakValue().unwrap_or(0.0) };
                if peak > 0.002 {
                    self.last_peak_at.insert(item.group_key.clone(), now);
                    active_now.insert(item.group_key.clone());
                }
            }
        }

        let mut changed = false;
        if let Ok(mut list) = self.shared_sessions.write() {
            for sess in list.iter_mut() {
                let recently_active = active_now.contains(&sess.key)
                    || self
                        .last_peak_at
                        .get(&sess.key)
                        .map(|t| now.duration_since(*t) <= hold_duration)
                        .unwrap_or(false);
                let new_playing = !sess.muted && sess.volume > 0.001 && recently_active;
                if sess.is_playing != new_playing {
                    sess.is_playing = new_playing;
                    changed = true;
                }
            }
        }

        if changed {
            self.notify_ui_if_active();
        }
    }

    fn apply_app_device(&mut self, key: &str, flow: EDataFlow, device_id: Option<&str>) {
        let Some(policy) = &self.policy else {
            return;
        };
        let mut seen_pids = HashSet::new();
        for item in &self.tracked {
            if item.group_key == key && item.pid != 0 && seen_pids.insert(item.pid) {
                let _ = policy.set_app_endpoint(item.pid, flow, device_id);
            }
        }
        // Yeni yönlendirme sonrası Windows durumunu tekrar senkronize et
        self.enumerate_sessions_across_all_devices();
    }
}

impl Drop for MixerWorkerState {
    fn drop(&mut self) {
        self.detach_endpoint_volume();
        self.detach_managers();
        unsafe {
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.device_notif);
        }
    }
}

fn run_mixer_worker(
    rx: Receiver<MixerCommand>,
    tx: Sender<MixerCommand>,
    shared_sessions: Arc<RwLock<Vec<MixerSessionInfo>>>,
    shared_system: Arc<RwLock<SystemAudioState>>,
    egui_ctx: eframe::egui::Context,
    mixer_ui_active: Arc<AtomicBool>,
) {
    let Ok(_com) = ComGuard::init_multithreaded() else {
        return;
    };
    let Ok(enumerator) = create_enumerator() else {
        return;
    };

    let device_notif: IMMNotificationClient = DeviceNotificationHandler { tx: tx.clone() }.into();
    unsafe {
        let _ = enumerator.RegisterEndpointNotificationCallback(&device_notif);
    }

    let policy = AppAudioPolicy::try_new();

    let mut state = MixerWorkerState {
        enumerator,
        device_notif,
        policy,
        endpoint_volume: None,
        managers: Vec::new(),
        tracked: Vec::new(),
        last_peak_at: HashMap::new(),
        icon_cache: HashMap::new(),
        tx,
        shared_sessions,
        shared_system,
        egui_ctx,
        mixer_ui_active,
    };

    state.rebuild_all();

    // Arka plandayken (mixer_ui_active == false) tamamen bloklayıcı rx.recv() -> %0 CPU.
    // Yalnızca Karıştırıcı sekmesi görünürken 160ms aralıkla aktif ses peak ölçümü yapılır.
    loop {
        let cmd = if state.mixer_ui_active.load(Ordering::Relaxed) {
            match rx.recv_timeout(Duration::from_millis(160)) {
                Ok(c) => c,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    state.poll_active_meters();
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            }
        };

        match cmd {
            MixerCommand::Wake => {
                if state.mixer_ui_active.load(Ordering::Relaxed) {
                    state.poll_active_meters();
                }
            }
            MixerCommand::SetMasterVolume(v) => state.apply_master_volume(v),
            MixerCommand::SetMasterMute(m) => state.apply_master_mute(m),
            MixerCommand::MasterVolumeChanged { volume, muted } => {
                if let Ok(mut sys) = state.shared_system.write() {
                    sys.master_volume = volume;
                    sys.master_muted = muted;
                }
                state.notify_ui_if_active();
            }
            MixerCommand::SetDefaultOutput(dev_id) => {
                let _ = set_system_default_endpoint(&dev_id);
                state.rebuild_all();
            }
            MixerCommand::SetDefaultInput(dev_id) => {
                let _ = set_system_default_endpoint(&dev_id);
                state.rebuild_all();
            }
            MixerCommand::SetVolume { key, volume } => state.apply_volume(&key, volume),
            MixerCommand::SetMute { key, muted } => state.apply_mute(&key, muted),
            MixerCommand::SetAppDevice {
                key,
                flow,
                device_id,
            } => state.apply_app_device(&key, flow, device_id.as_deref()),
            MixerCommand::RefreshAll | MixerCommand::RefreshSessions => {
                let mut need_full = matches!(cmd, MixerCommand::RefreshAll);
                let mut should_shutdown = false;
                while let Ok(extra) = rx.try_recv() {
                    match extra {
                        MixerCommand::Shutdown => {
                            should_shutdown = true;
                            break;
                        }
                        MixerCommand::RefreshAll => need_full = true,
                        MixerCommand::RefreshSessions | MixerCommand::Wake => {}
                        MixerCommand::SetMasterVolume(v) => state.apply_master_volume(v),
                        MixerCommand::SetMasterMute(m) => state.apply_master_mute(m),
                        MixerCommand::MasterVolumeChanged { volume, muted } => {
                            if let Ok(mut sys) = state.shared_system.write() {
                                sys.master_volume = volume;
                                sys.master_muted = muted;
                            }
                        }
                        MixerCommand::SetDefaultOutput(d) => {
                            let _ = set_system_default_endpoint(&d);
                            need_full = true;
                        }
                        MixerCommand::SetDefaultInput(d) => {
                            let _ = set_system_default_endpoint(&d);
                            need_full = true;
                        }
                        MixerCommand::SetVolume { key, volume } => state.apply_volume(&key, volume),
                        MixerCommand::SetMute { key, muted } => state.apply_mute(&key, muted),
                        MixerCommand::SetAppDevice {
                            key,
                            flow,
                            device_id,
                        } => state.apply_app_device(&key, flow, device_id.as_deref()),
                    }
                }
                if should_shutdown {
                    break;
                }
                if need_full {
                    state.rebuild_all();
                } else {
                    state.enumerate_sessions_across_all_devices();
                }
            }
            MixerCommand::Shutdown => break,
        }
    }
}

// ----------------------------------------------------------------------------
// Süreç Adı ve Gerçek DPI RGBA İkon Çıkarma Yardımcıları
// ----------------------------------------------------------------------------

fn read_session_display_name(ctrl2: &IAudioSessionControl2) -> String {
    unsafe {
        let Ok(pwstr) = ctrl2.GetDisplayName() else {
            return String::new();
        };
        let s = pwstr.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.0 as *const _));
        s.trim().to_string()
    }
}

fn query_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }
}

fn prettify_exe_name(stem: &str) -> String {
    let lower = stem.to_lowercase();
    match lower.as_str() {
        "chrome" => "Google Chrome".to_string(),
        "msedge" => "Microsoft Edge".to_string(),
        "firefox" => "Firefox".to_string(),
        "brave" => "Brave".to_string(),
        "opera" => "Opera".to_string(),
        "spotify" => "Spotify".to_string(),
        "discord" => "Discord".to_string(),
        "vlc" => "VLC Media Player".to_string(),
        "steam" => "Steam".to_string(),
        _ => {
            let mut chars = stem.chars();
            match chars.next() {
                None => "App".to_string(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        }
    }
}

fn extract_exe_icon(exe_path: &str) -> Option<MixerIcon> {
    let wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut shfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || shfi.hIcon.0.is_null() {
            return None;
        }
        let icon = hicon_to_mixer_icon(shfi.hIcon);
        let _ = DestroyIcon(shfi.hIcon);
        icon
    }
}

unsafe fn hicon_to_mixer_icon(hicon: HICON) -> Option<MixerIcon> {
    let mut info = ICONINFO::default();
    if GetIconInfo(hicon, &mut info).is_err() {
        return None;
    }

    let mut bm = BITMAP::default();
    let got_bm = if !info.hbmColor.is_invalid() {
        GetObjectW(
            info.hbmColor,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut _),
        )
    } else {
        0
    };

    let width = if got_bm > 0 && bm.bmWidth > 0 {
        bm.bmWidth as usize
    } else {
        32
    };
    let height = if got_bm > 0 && bm.bmHeight > 0 {
        bm.bmHeight as usize
    } else {
        32
    };

    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = width as i32;
    bmi.bmiHeader.biHeight = -(height as i32);
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB.0;

    let mut pixels = vec![0u8; width * height * 4];
    let hdc = GetDC(HWND(std::ptr::null_mut()));
    let got = if !hdc.is_invalid() && !info.hbmColor.is_invalid() {
        GetDIBits(
            hdc,
            info.hbmColor,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    } else {
        0
    };

    if !hdc.is_invalid() {
        let _ = ReleaseDC(HWND(std::ptr::null_mut()), hdc);
    }
    if !info.hbmColor.is_invalid() {
        let _ = DeleteObject(info.hbmColor);
    }
    if !info.hbmMask.is_invalid() {
        let _ = DeleteObject(info.hbmMask);
    }

    if got == 0 {
        return None;
    }

    let mut any_alpha = false;
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        if px[3] != 0 {
            any_alpha = true;
        }
    }
    if !any_alpha {
        for px in pixels.as_chunks_mut::<4>().0 {
            if px[0] != 0 || px[1] != 0 || px[2] != 0 {
                px[3] = 255;
            }
        }
    }

    Some(MixerIcon {
        width,
        height,
        rgba: Arc::new(pixels),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prettify_exe_name() {
        assert_eq!(prettify_exe_name("chrome"), "Google Chrome");
        assert_eq!(prettify_exe_name("msedge"), "Microsoft Edge");
        assert_eq!(prettify_exe_name("spotify"), "Spotify");
        assert_eq!(prettify_exe_name("customApp"), "CustomApp");
    }

    #[test]
    fn test_wasapi_session_enumeration() {
        let _com = ComGuard::init_multithreaded().expect("COM init should succeed");
        let enumerator = create_enumerator().expect("MMDeviceEnumerator should succeed");
        let Ok(device) = (unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }) else {
            // Headless CI ortamlarında aktif ses çıkış cihazı bulunmayabilir.
            return;
        };
        let mgr: IAudioSessionManager2 = unsafe {
            device
                .Activate(CLSCTX_ALL, None)
                .expect("IAudioSessionManager2 activation should succeed")
        };
        let session_enum = unsafe {
            mgr.GetSessionEnumerator()
                .expect("GetSessionEnumerator should succeed")
        };
        let count = unsafe { session_enum.GetCount().expect("GetCount should succeed") };
        assert!(count >= 1, "En az Sistem Sesleri oturumu bulunmalıdır");
    }
}
