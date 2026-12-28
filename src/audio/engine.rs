// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

use crate::audio::devices::{create_enumerator, get_device_by_id, get_device_id, ComGuard};
use crate::audio::dsp::{
    apply_gain_and_soft_clip, compute_peak, downmix_i16_to_stereo_f32, downmix_to_stereo_f32,
    StereoDelayLine,
};
use crate::audio::{TargetControl, TargetStatus, MAX_DELAY_MS};
use anyhow::{anyhow, Context, Result};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    IAudioCaptureClient, IAudioClient, IAudioRenderClient, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
    WAVE_FORMAT_PCM,
};
use windows::Win32::Media::KernelStreaming::{
    SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, WAVE_FORMAT_EXTENSIBLE,
};
use windows::Win32::Media::Multimedia::{
    KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, WAVE_FORMAT_IEEE_FLOAT,
};
use windows::Win32::System::Com::{CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// Tek bir hedef cihazın canlı akış verisi.
struct ActiveTarget {
    stop_flag: Arc<AtomicBool>,
    control: Arc<TargetControl>,
    join_handle: Option<JoinHandle<()>>,
}

struct ProducerEntry {
    device_id: String,
    producer: HeapProd<f32>,
}

/// Çoklu çıkışlı WASAPI Loopback ses yönlendirme motoru.
pub struct AudioEngine {
    running: Arc<AtomicBool>,
    source_peak_bits: Arc<AtomicU32>,
    source_sample_rate: Arc<AtomicU32>,
    active_source_id: Arc<RwLock<Option<String>>>,
    last_error: Arc<RwLock<Option<String>>>,
    producers: Arc<Mutex<Vec<ProducerEntry>>>,
    targets: HashMap<String, ActiveTarget>,
    capture_thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            source_peak_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
            source_sample_rate: Arc::new(AtomicU32::new(48_000)),
            active_source_id: Arc::new(RwLock::new(None)),
            last_error: Arc::new(RwLock::new(None)),
            producers: Arc::new(Mutex::new(Vec::new())),
            targets: HashMap::new(),
            capture_thread: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn source_peak(&self) -> f32 {
        f32::from_bits(self.source_peak_bits.load(Ordering::Relaxed))
    }

    pub fn source_sample_rate(&self) -> u32 {
        self.source_sample_rate.load(Ordering::Relaxed)
    }

    pub fn active_source_id(&self) -> Option<String> {
        self.active_source_id
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Yönlendirmeyi başlatır: seçili kaynak cihazdan WASAPI Loopback yakalama açar
    /// ve belirtilen hedef cihazlara eşzamanlı akış başlatır.
    pub fn start(
        &mut self,
        source_device_id: Option<String>,
        initial_targets: Vec<(String, Arc<TargetControl>)>,
    ) -> Result<()> {
        self.stop();
        *self.last_error.write().unwrap_or_else(|e| e.into_inner()) = None;

        // Kaynak cihazın örnekleme hızını ve gerçek ID'sini önceden doğrula.
        let (resolved_source_id, sample_rate) = probe_source_device(source_device_id.as_deref())?;

        self.source_sample_rate.store(sample_rate, Ordering::Relaxed);
        *self
            .active_source_id
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(resolved_source_id.clone());
        self.running.store(true, Ordering::SeqCst);

        // Hedefleri başlat (kaynak cihazla aynı olanı geri beslemeyi önlemek için atla).
        for (target_id, control) in initial_targets {
            if target_id == resolved_source_id {
                control.set_status(TargetStatus::Idle);
                continue;
            }
            self.add_target_internal(target_id, control, sample_rate);
        }

        // Loopback yakalama thread'ini başlat.
        let running = Arc::clone(&self.running);
        let source_peak_bits = Arc::clone(&self.source_peak_bits);
        let producers = Arc::clone(&self.producers);
        let last_error = Arc::clone(&self.last_error);

        let handle = thread::Builder::new()
            .name("daphne-capture".into())
            .spawn(move || {
                if let Err(err) = run_capture_loop(
                    &resolved_source_id,
                    &running,
                    &source_peak_bits,
                    &producers,
                ) {
                    *last_error.write().unwrap_or_else(|e| e.into_inner()) =
                        Some(format!("Kaynak yakalama hatası: {err}"));
                    running.store(false, Ordering::SeqCst);
                }
                source_peak_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
            })
            .context("Yakalama thread'i başlatılamadı")?;

        self.capture_thread = Some(handle);
        Ok(())
    }

    /// Çalışma sırasında canlı olarak yeni bir hedef cihaz ekler.
    pub fn enable_target(&mut self, target_id: String, control: Arc<TargetControl>) {
        if !self.is_running() {
            return;
        }
        if self.active_source_id().as_deref() == Some(target_id.as_str()) {
            control.set_status(TargetStatus::Idle);
            return;
        }
        if self.targets.contains_key(&target_id) {
            return;
        }
        let sample_rate = self.source_sample_rate();
        self.add_target_internal(target_id, control, sample_rate);
    }

    /// Çalışma sırasında canlı olarak bir hedef cihazı kapatır.
    pub fn disable_target(&mut self, target_id: &str) {
        {
            let mut prods = self.producers.lock().unwrap_or_else(|e| e.into_inner());
            prods.retain(|p| p.device_id != target_id);
        }
        if let Some(mut active) = self.targets.remove(target_id) {
            active.stop_flag.store(true, Ordering::SeqCst);
            if let Some(handle) = active.join_handle.take() {
                let _ = handle.join();
            }
            active.control.set_peak(0.0);
            active.control.set_status(TargetStatus::Idle);
        }
    }

    fn add_target_internal(
        &mut self,
        target_id: String,
        control: Arc<TargetControl>,
        sample_rate: u32,
    ) {
        // Yaklaşık 150 ms stereo halka tampon (drift kontrolü ile düşük gecikme)
        let rb_capacity = ((sample_rate as usize * 150) / 1000).max(2048) * 2;
        let rb = HeapRb::<f32>::new(rb_capacity);
        let (producer, consumer) = rb.split();

        let stop_flag = Arc::new(AtomicBool::new(false));
        let engine_running = Arc::clone(&self.running);
        let stop_flag_clone = Arc::clone(&stop_flag);
        let control_clone = Arc::clone(&control);
        let target_id_clone = target_id.clone();

        {
            let mut prods = self.producers.lock().unwrap_or_else(|e| e.into_inner());
            prods.push(ProducerEntry {
                device_id: target_id.clone(),
                producer,
            });
        }

        let handle = thread::Builder::new()
            .name(format!(
                "daphne-render-{}",
                &target_id[..target_id.len().min(8)]
            ))
            .spawn(move || {
                control_clone.set_status(TargetStatus::Running);
                if let Err(err) = run_render_loop(
                    &target_id_clone,
                    sample_rate,
                    consumer,
                    &engine_running,
                    &stop_flag_clone,
                    &control_clone,
                ) {
                    control_clone.set_status(TargetStatus::Error(err.to_string()));
                } else {
                    control_clone.set_status(TargetStatus::Idle);
                }
                control_clone.set_peak(0.0);
            })
            .ok();

        self.targets.insert(
            target_id,
            ActiveTarget {
                stop_flag,
                control,
                join_handle: handle,
            },
        );
    }

    /// Tüm yakalama ve çıkış akışlarını güvenli şekilde durdurur.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);

        if let Some(handle) = self.capture_thread.take() {
            let _ = handle.join();
        }

        {
            let mut prods = self.producers.lock().unwrap_or_else(|e| e.into_inner());
            prods.clear();
        }

        for (_, mut active) in self.targets.drain() {
            active.stop_flag.store(true, Ordering::SeqCst);
            if let Some(handle) = active.join_handle.take() {
                let _ = handle.join();
            }
            active.control.set_peak(0.0);
            active.control.set_status(TargetStatus::Idle);
        }

        self.source_peak_bits
            .store(0.0f32.to_bits(), Ordering::Relaxed);
        *self
            .active_source_id
            .write()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// İstenen gecikmeye göre en küçük uygun kademeli tampon kapasitesini döndürür (bellek tasarrufu).
fn delay_tier_ms(delay_ms: u32) -> u32 {
    if delay_ms <= 1000 {
        1050
    } else if delay_ms <= 2000 {
        2050
    } else {
        MAX_DELAY_MS + 50
    }
}

/// Kaynak cihazın ID'sini ve örnekleme hızını sorgular.
fn probe_source_device(source_id: Option<&str>) -> Result<(String, u32)> {
    let _com = ComGuard::init_multithreaded()?;
    let enumerator = create_enumerator()?;
    let device = get_device_by_id(&enumerator, source_id)?;
    let resolved_id = get_device_id(&device)?;

    unsafe {
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .context("Kaynak IAudioClient açılamadı")?;
        let mix_ptr = client
            .GetMixFormat()
            .context("Kaynak ses formatı alınamadı")?;
        let sample_rate = (*mix_ptr).nSamplesPerSec;
        CoTaskMemFree(Some(mix_ptr as *const _));
        Ok((resolved_id, sample_rate))
    }
}

/// Stereo 32-bit IEEE Float WAVEFORMATEXTENSIBLE yapısı oluşturur.
fn make_stereo_f32_format(sample_rate: u32) -> WAVEFORMATEXTENSIBLE {
    let channels: u16 = 2;
    let bits_per_sample: u16 = 32;
    let block_align: u16 = channels * (bits_per_sample / 8);
    let avg_bytes_per_sec: u32 = sample_rate * block_align as u32;

    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: avg_bytes_per_sec,
            nBlockAlign: block_align,
            wBitsPerSample: bits_per_sample,
            cbSize: 22,
        },
        Samples: windows::Win32::Media::Audio::WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: bits_per_sample,
        },
        dwChannelMask: SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT,
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    }
}

/// Kaynak cihazdan WASAPI Loopback ile ses yakalayıp tüm hedef üreticilere dağıtır.
fn run_capture_loop(
    source_id: &str,
    running: &AtomicBool,
    source_peak_bits: &AtomicU32,
    producers: &Mutex<Vec<ProducerEntry>>,
) -> Result<()> {
    let _com = ComGuard::init_multithreaded()?;
    let enumerator = create_enumerator()?;
    let device = get_device_by_id(&enumerator, Some(source_id))?;

    unsafe {
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .context("Loopback IAudioClient açılamadı")?;

        let mix_ptr = client
            .GetMixFormat()
            .context("Loopback mix format alınamadı")?;
        let format_tag = (*mix_ptr).wFormatTag;
        let channels = (*mix_ptr).nChannels as usize;
        let bits_per_sample = (*mix_ptr).wBitsPerSample;

        let is_float = if format_tag == WAVE_FORMAT_IEEE_FLOAT as u16 {
            true
        } else if format_tag == WAVE_FORMAT_EXTENSIBLE as u16 {
            let ext_ptr = mix_ptr as *const WAVEFORMATEXTENSIBLE;
            let subformat = std::ptr::addr_of!((*ext_ptr).SubFormat).read_unaligned();
            subformat == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        } else {
            false
        };

        let is_pcm16 = !is_float && bits_per_sample == 16 && (format_tag == WAVE_FORMAT_PCM as u16 || format_tag == WAVE_FORMAT_EXTENSIBLE as u16);

        if !is_float && !is_pcm16 {
            CoTaskMemFree(Some(mix_ptr as *const _));
            return Err(anyhow!(
                "Desteklenmeyen kaynak ses formatı (tag={format_tag}, bit={bits_per_sample})"
            ));
        }

        // 20 ms paylaşımlı loopback tamponu
        let init_res = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            200_000,
            0,
            mix_ptr,
            None,
        );
        CoTaskMemFree(Some(mix_ptr as *const _));
        init_res.context("Loopback Initialize başarısız")?;

        let capture_client: IAudioCaptureClient = client
            .GetService()
            .context("IAudioCaptureClient alınamadı")?;

        client.Start().context("Loopback akışı başlatılamadı")?;

        let mut stereo_buf: Vec<f32> = Vec::with_capacity(4096);
        let mut smoothed_peak: f32 = 0.0;

        while running.load(Ordering::Relaxed) {
            let mut packet_frames = capture_client
                .GetNextPacketSize()
                .context("GetNextPacketSize başarısız (cihaz bağlantısı kesilmiş olabilir)")?;

            if packet_frames == 0 {
                // Ses çalmıyorken VU metreyi yumuşakça sıfıra indir ve CPU'yu dinlendir.
                smoothed_peak *= 0.80;
                source_peak_bits.store(smoothed_peak.to_bits(), Ordering::Relaxed);
                thread::sleep(Duration::from_millis(4));
                continue;
            }

            while packet_frames > 0 && running.load(Ordering::Relaxed) {
                let mut data_ptr = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;

                capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    .context("Loopback GetBuffer başarısız")?;

                let frame_count = num_frames as usize;
                let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;

                if is_silent || data_ptr.is_null() {
                    stereo_buf.clear();
                    stereo_buf.resize(frame_count * 2, 0.0);
                } else if is_float {
                    let sample_slice =
                        std::slice::from_raw_parts(data_ptr as *const f32, frame_count * channels);
                    downmix_to_stereo_f32(sample_slice, channels, &mut stereo_buf);
                } else {
                    let sample_slice =
                        std::slice::from_raw_parts(data_ptr as *const i16, frame_count * channels);
                    downmix_i16_to_stereo_f32(sample_slice, channels, &mut stereo_buf);
                }

                capture_client
                    .ReleaseBuffer(num_frames)
                    .context("Loopback ReleaseBuffer başarısız")?;

                let peak = compute_peak(&stereo_buf);
                smoothed_peak = peak.max(smoothed_peak * 0.82);
                source_peak_bits.store(smoothed_peak.to_bits(), Ordering::Relaxed);

                // Tüm etkin hedef üreticilere kilitsiz halka tampon üzerinden dağıt (try_lock ile yakalama thread'i asla beklemez).
                if let Ok(mut prods) = producers.try_lock() {
                    for entry in prods.iter_mut() {
                        let _ = entry.producer.push_slice(&stereo_buf);
                    }
                }

                packet_frames = capture_client.GetNextPacketSize().unwrap_or(0);
            }
        }

        let _ = client.Stop();
    }

    Ok(())
}

/// Hedef çıkış cihazına olay güdümlü (event-driven) WASAPI Render akışı yazar.
fn run_render_loop(
    target_id: &str,
    sample_rate: u32,
    mut consumer: HeapCons<f32>,
    engine_running: &AtomicBool,
    stop_flag: &AtomicBool,
    control: &TargetControl,
) -> Result<()> {
    let _com = ComGuard::init_multithreaded()?;
    let enumerator = create_enumerator()?;
    let device = get_device_by_id(&enumerator, Some(target_id))?;

    unsafe {
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .context("Hedef IAudioClient açılamadı")?;

        let format = make_stereo_f32_format(sample_rate);
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                200_000, // 20 ms
                0,
                &format.Format as *const WAVEFORMATEX,
                None,
            )
            .context("Hedef cihaz başlatılamadı")?;

        let event: HANDLE = CreateEventW(None, false, false, None)
            .context("WASAPI olay nesnesi (event) oluşturulamadı")?;

        if let Err(e) = client.SetEventHandle(event) {
            let _ = CloseHandle(event);
            return Err(e).context("SetEventHandle başarısız");
        }

        let buffer_frames = client
            .GetBufferSize()
            .context("Hedef tampon boyutu alınamadı")?;
        let render_client: IAudioRenderClient = client
            .GetService()
            .context("IAudioRenderClient alınamadı")?;

        // Başlangıç tamponunu sessizlikle doldur.
        if let Ok(ptr) = render_client.GetBuffer(buffer_frames) {
            std::ptr::write_bytes(ptr, 0, (buffer_frames as usize) * 8);
            let _ = render_client.ReleaseBuffer(buffer_frames, 0);
        }

        if let Err(e) = client.Start() {
            let _ = CloseHandle(event);
            return Err(e).context("Hedef ses akışı başlatılamadı");
        }

        let mut work_buf: Vec<f32> = Vec::with_capacity((buffer_frames as usize) * 2);
        // Gecikme hattı yalnızca delay_ms > 0 olduğunda tembel (lazy) ayrılır; bellek tasarrufu sağlar.
        let mut delay_line: Option<StereoDelayLine> = None;
        // Gecikme birikmesini (clock drift) önlemek için maksimum ~45 ms tampon eşiği
        let max_backlog_samples = ((sample_rate as usize * 45) / 1000).max(1024) * 2;
        let mut smoothed_peak: f32 = 0.0;

        let mut loop_result: Result<()> = Ok(());

        while engine_running.load(Ordering::Relaxed) && !stop_flag.load(Ordering::Relaxed) {
            let wait = WaitForSingleObject(event, 100);
            if wait != WAIT_OBJECT_0 {
                continue;
            }

            let padding = match client.GetCurrentPadding() {
                Ok(p) => p,
                Err(e) => {
                    loop_result = Err(anyhow!("Cihaz bağlantısı kesildi: {e}"));
                    break;
                }
            };

            let frames_available = buffer_frames.saturating_sub(padding);
            if frames_available == 0 {
                continue;
            }

            let samples_needed = (frames_available as usize) * 2;

            // Saat kayması (clock drift) nedeniyle tampon çok büyüdüyse eski örnekleri at.
            let occupied = consumer.occupied_len();
            if occupied > max_backlog_samples + samples_needed {
                let to_skip = (occupied - max_backlog_samples / 2) & !1; // Stereo hizalı atla
                consumer.skip(to_skip);
            }

            work_buf.resize(samples_needed, 0.0);
            let read_count = consumer.pop_slice(&mut work_buf);
            if read_count < samples_needed {
                work_buf[read_count..].fill(0.0);
            }

            let delay_ms = control.delay_ms();
            if delay_ms > 0 {
                // Kademeli bellek tahsisi: 0-1000 ms için 1050 ms, 1001-2000 ms için 2050 ms, 2001-3000 ms için 3050 ms.
                let needed_tier = delay_tier_ms(delay_ms);
                let needs_realloc = delay_line
                    .as_ref()
                    .map(|dl| dl.capacity_ms() != needed_tier)
                    .unwrap_or(true);
                if needs_realloc {
                    delay_line = Some(StereoDelayLine::new(sample_rate, needed_tier));
                }
                if let Some(dl) = delay_line.as_mut() {
                    dl.process(&mut work_buf, delay_ms);
                }
            } else if delay_line.is_some() {
                delay_line = None;
            }

            apply_gain_and_soft_clip(&mut work_buf, control.volume(), control.is_muted());

            let peak = compute_peak(&work_buf);
            smoothed_peak = peak.max(smoothed_peak * 0.80);
            control.set_peak(smoothed_peak);

            match render_client.GetBuffer(frames_available) {
                Ok(dst_ptr) => {
                    let dst_slice =
                        std::slice::from_raw_parts_mut(dst_ptr as *mut f32, samples_needed);
                    dst_slice.copy_from_slice(&work_buf);
                    if let Err(e) = render_client.ReleaseBuffer(frames_available, 0) {
                        loop_result = Err(anyhow!("ReleaseBuffer hatası: {e}"));
                        break;
                    }
                }
                Err(e) => {
                    loop_result = Err(anyhow!("GetBuffer hatası: {e}"));
                    break;
                }
            }
        }

        let _ = client.Stop();
        let _ = CloseHandle(event);
        loop_result
    }
}
