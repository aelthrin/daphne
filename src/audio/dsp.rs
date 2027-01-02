// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0

/// Herhangi bir kanal sayısındaki f32 PCM verisini stereo (2 kanal) f32'ye dönüştürür.
pub fn downmix_to_stereo_f32(input: &[f32], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    if channels == 0 || input.is_empty() {
        return;
    }

    let frames = input.len() / channels;
    out.reserve(frames * 2);

    match channels {
        1 => {
            for &s in &input[..frames] {
                out.push(s);
                out.push(s);
            }
        }
        2 => {
            out.extend_from_slice(&input[..frames * 2]);
        }
        _ => {
            // Çok kanallı (5.1 / 7.1 vb.): FL (0), FR (1) + varsa Center (2) dengeli karışım
            for frame in input.chunks_exact(channels) {
                let mut left = frame[0];
                let mut right = frame[1];
                if channels >= 3 {
                    let center = frame[2] * std::f32::consts::FRAC_1_SQRT_2;
                    left = (left + center).clamp(-1.0, 1.0);
                    right = (right + center).clamp(-1.0, 1.0);
                }
                out.push(left);
                out.push(right);
            }
        }
    }
}

/// 16-bit signed integer PCM verisini stereo f32'ye dönüştürür (yedek uyumluluk yolu).
pub fn downmix_i16_to_stereo_f32(input: &[i16], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    if channels == 0 || input.is_empty() {
        return;
    }
    let scale = 1.0 / 32768.0;
    let frames = input.len() / channels;
    out.reserve(frames * 2);

    match channels {
        1 => {
            for &s in &input[..frames] {
                let f = (s as f32) * scale;
                out.push(f);
                out.push(f);
            }
        }
        _ => {
            for frame in input.chunks_exact(channels) {
                let left = (frame[0] as f32) * scale;
                let right = (frame[1] as f32) * scale;
                out.push(left);
                out.push(right);
            }
        }
    }
}

/// Ses seviyesi kazancı ve yumuşak kırpma (soft clip) uygular.
pub fn apply_gain_and_soft_clip(samples: &mut [f32], gain: f32, muted: bool) {
    if muted || gain <= 0.0001 {
        samples.fill(0.0);
        return;
    }

    if (gain - 1.0).abs() < 0.0001 {
        return;
    }

    for s in samples.iter_mut() {
        let boosted = *s * gain;
        *s = if boosted.abs() > 0.95 {
            boosted.tanh()
        } else {
            boosted
        };
    }
}

/// Stereo örnekler için tepe (peak) genlik değerini [0.0, 1.0] aralığında hesaplar.
pub fn compute_peak(samples: &[f32]) -> f32 {
    let mut peak = 0.0f32;
    for &s in samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
    }
    peak.min(1.0)
}

/// Sabit bellekli, sıfır tahsisli (zero-allocation) stereo gecikme hattı.
/// Kablolu + Bluetooth kulaklık veya görüntü senkronizasyonu için 0..=3000 ms gecikme sağlar.
pub struct StereoDelayLine {
    buffer: Vec<f32>,
    write_pos: usize,
    sample_rate: u32,
    max_frames: usize,
    capacity_ms: u32,
}

impl StereoDelayLine {
    pub fn new(sample_rate: u32, max_delay_ms: u32) -> Self {
        let max_frames = ((sample_rate as u64 * max_delay_ms as u64) / 1000) as usize + 64;
        Self {
            buffer: vec![0.0; max_frames * 2],
            write_pos: 0,
            sample_rate,
            max_frames,
            capacity_ms: max_delay_ms,
        }
    }

    pub fn capacity_ms(&self) -> u32 {
        self.capacity_ms
    }

    /// Verilen stereo tampona yerinde (in-place) gecikme uygular.
    pub fn process(&mut self, stereo_samples: &mut [f32], delay_ms: u32) {
        let delay_frames = (((self.sample_rate as u64 * delay_ms as u64) / 1000) as usize)
            .min(self.max_frames - 1);

        for frame in stereo_samples.as_chunks_mut::<2>().0 {
            let write_idx = self.write_pos * 2;
            self.buffer[write_idx] = frame[0];
            self.buffer[write_idx + 1] = frame[1];

            if delay_frames > 0 {
                let read_pos = (self.write_pos + self.max_frames - delay_frames) % self.max_frames;
                let read_idx = read_pos * 2;
                frame[0] = self.buffer[read_idx];
                frame[1] = self.buffer[read_idx + 1];
            }

            self.write_pos = (self.write_pos + 1) % self.max_frames;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_downmix_mono_to_stereo() {
        let input = [0.25f32, -0.5, 0.75];
        let mut out = Vec::new();
        downmix_to_stereo_f32(&input, 1, &mut out);
        assert_eq!(out, vec![0.25, 0.25, -0.5, -0.5, 0.75, 0.75]);
    }

    #[test]
    fn test_downmix_5_1_to_stereo() {
        // FL, FR, C, LFE, RL, RR
        let input = [0.2f32, 0.4, 0.2, 0.0, 0.0, 0.0];
        let mut out = Vec::new();
        downmix_to_stereo_f32(&input, 6, &mut out);
        assert_eq!(out.len(), 2);
        assert!((out[0] - (0.2 + 0.2 * std::f32::consts::FRAC_1_SQRT_2)).abs() < 1e-4);
        assert!((out[1] - (0.4 + 0.2 * std::f32::consts::FRAC_1_SQRT_2)).abs() < 1e-4);
    }

    #[test]
    fn test_gain_mute_and_soft_clip() {
        let mut buf = [0.5f32, -0.8, 1.0];
        apply_gain_and_soft_clip(&mut buf, 2.0, false);
        assert!(buf[0] <= 1.0 && buf[0] > 0.7);
        assert!(buf[1] >= -1.0 && buf[1] < -0.7);
        assert!(buf[2] <= 1.0);

        apply_gain_and_soft_clip(&mut buf, 1.5, true);
        assert_eq!(buf, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn test_delay_line_exact_offset() {
        // 1000 Hz => 1 frame == 1 ms
        let mut delay = StereoDelayLine::new(1000, 100);
        let mut samples = vec![1.0, -1.0, 0.5, -0.5, 0.25, -0.25, 0.0, 0.0, 0.0, 0.0];
        delay.process(&mut samples, 2); // 2 ms == 2 frame gecikme
        assert_eq!(&samples[0..4], &[0.0, 0.0, 0.0, 0.0]);
        assert_eq!(&samples[4..6], &[1.0, -1.0]);
        assert_eq!(&samples[6..8], &[0.5, -0.5]);
        assert_eq!(&samples[8..10], &[0.25, -0.25]);
    }

    #[test]
    fn test_delay_line_3000ms_at_48khz() {
        let mut delay = StereoDelayLine::new(48_000, 3050);
        // 3000 ms @ 48 kHz = 144_000 frame
        let mut impulse = vec![0.0f32; 480 * 2]; // 10 ms bloklar
        impulse[0] = 0.8;
        impulse[1] = -0.8;
        delay.process(&mut impulse, 3000);
        assert_eq!(impulse[0], 0.0);

        // 2990 ms daha sessiz blok işle (299 * 10 ms = 2990 ms)
        let mut block = vec![0.0f32; 480 * 2];
        for _ in 0..299 {
            block.fill(0.0);
            delay.process(&mut block, 3000);
            assert_eq!(block[0], 0.0);
        }

        // 3000 ms dolduğunda ilk örneğimiz geri dönmeli
        block.fill(0.0);
        delay.process(&mut block, 3000);
        assert!((block[0] - 0.8).abs() < 1e-6);
        assert!((block[1] + 0.8).abs() < 1e-6);
    }

    #[test]
    fn test_compute_peak() {
        assert!((compute_peak(&[0.1, -0.65, 0.4]) - 0.65).abs() < 1e-6);
        assert_eq!(compute_peak(&[2.0, -3.0]), 1.0);
    }
}
