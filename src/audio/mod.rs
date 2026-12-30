// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

pub mod devices;
pub mod dsp;
pub mod engine;
pub mod mixer;
pub mod policy;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

/// Desteklenen maksimum gecikme telafisi (3 saniye).
pub const MAX_DELAY_MS: u32 = 3000;

/// Windows ses çıkış cihazı bilgisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Bir hedef çıkışın çalışma durumu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetStatus {
    Idle,
    Running,
    Error(String),
}

/// Ses thread'i ile UI arasında kilitsiz (atomic) paylaşılan hedef kontrol verisi.
pub struct TargetControl {
    volume_bits: AtomicU32,
    muted: AtomicBool,
    delay_ms: AtomicU32,
    peak_bits: AtomicU32,
    status: RwLock<TargetStatus>,
}

impl TargetControl {
    pub fn new(volume: f32, muted: bool, delay_ms: u32) -> Arc<Self> {
        Arc::new(Self {
            volume_bits: AtomicU32::new(volume.clamp(0.0, 2.0).to_bits()),
            muted: AtomicBool::new(muted),
            delay_ms: AtomicU32::new(delay_ms.min(MAX_DELAY_MS)),
            peak_bits: AtomicU32::new(0.0f32.to_bits()),
            status: RwLock::new(TargetStatus::Idle),
        })
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    pub fn set_volume(&self, v: f32) {
        self.volume_bits
            .store(v.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    pub fn set_muted(&self, m: bool) {
        self.muted.store(m, Ordering::Relaxed);
    }

    pub fn delay_ms(&self) -> u32 {
        self.delay_ms.load(Ordering::Relaxed)
    }

    pub fn set_delay_ms(&self, ms: u32) {
        self.delay_ms.store(ms.min(MAX_DELAY_MS), Ordering::Relaxed);
    }

    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak_bits.load(Ordering::Relaxed))
    }

    pub fn set_peak(&self, p: f32) {
        self.peak_bits
            .store(p.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn status(&self) -> TargetStatus {
        self.status
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_status(&self, status: TargetStatus) {
        *self.status.write().unwrap_or_else(|e| e.into_inner()) = status;
    }
}
