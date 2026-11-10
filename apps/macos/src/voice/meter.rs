//! PCM16 音量表：以 RMS 映射 -54 至 -6 dBFS，不存储录音或转写文字。

#[derive(Default)]
pub struct AudioMeter {
    level: f32,
}

impl AudioMeter {
    pub fn update(&mut self, pcm: &[u8]) {
        let mut sum = 0.0;
        let mut count = 0;
        for pair in pcm.chunks_exact(2) {
            let sample = f32::from(i16::from_le_bytes([pair[0], pair[1]])) / 32768.0;
            sum += sample * sample;
            count += 1;
        }
        let rms = if count == 0 {
            0.0
        } else {
            (sum / count as f32).sqrt()
        };
        let db = 20.0 * rms.max(0.000_001).log10();
        let target = ((db + 54.0) / 48.0).clamp(0.0, 1.0);
        // 上升快、回落缓，采样只用于显示，不影响识别音频。
        self.level = if target > self.level {
            target
        } else {
            self.level * 0.7 + target * 0.3
        };
    }

    pub fn level(&self) -> f32 {
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_stays_flat_and_real_samples_raise_then_decay() {
        let mut meter = AudioMeter::default();
        meter.update(&[0; 640]);
        assert_eq!(meter.level(), 0.0);
        meter.update(&16384_i16.to_le_bytes().repeat(320));
        assert!(meter.level() > 0.99);
        meter.update(&[0; 640]);
        assert!((0.6..0.8).contains(&meter.level()));
        for _ in 0..30 {
            meter.update(&[0; 640]);
        }
        assert!(meter.level() < 0.001);
    }
}
