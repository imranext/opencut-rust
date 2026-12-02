use serde::{Deserialize, Serialize};
use std::ops::{Add, Div, Mul, Neg, Sub};

pub const TICKS_PER_SECOND: i64 = 120_000;
const TICKS_PER_SECOND_F64: f64 = TICKS_PER_SECOND as f64;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_MINUTE: i64 = 60;
const CENTISECONDS_PER_SECOND: i64 = 100;
const TICKS_PER_CENTISECOND: i64 = TICKS_PER_SECOND / CENTISECONDS_PER_SECOND;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct FrameRate {
    pub numerator: u32,
    pub denominator: u32,
}

impl FrameRate {
    pub const FPS_24: Self = Self { numerator: 24, denominator: 1 };
    pub const FPS_25: Self = Self { numerator: 25, denominator: 1 };
    pub const FPS_30: Self = Self { numerator: 30, denominator: 1 };
    pub const FPS_60: Self = Self { numerator: 60, denominator: 1 };
    pub const FPS_120: Self = Self { numerator: 120, denominator: 1 };

    pub const PRESETS: &'static [(Self, &'static str)] = &[
        (Self::FPS_24, "24 fps"),
        (Self::FPS_25, "25 fps"),
        (Self::FPS_30, "30 fps"),
        (Self::FPS_60, "60 fps"),
        (Self::FPS_120, "120 fps"),
    ];

    #[allow(dead_code)]
    pub const fn new(numerator: u32, denominator: u32) -> Self {
        Self { numerator, denominator }
    }

    pub fn as_f64(self) -> f64 {
        if self.denominator == 0 {
            30.0
        } else {
            self.numerator as f64 / self.denominator as f64
        }
    }

    pub fn ticks_per_frame(self) -> i64 {
        if self.numerator == 0 || self.denominator == 0 {
            return TICKS_PER_SECOND / 30;
        }
        ((TICKS_PER_SECOND as i128 * self.denominator as i128) / self.numerator as i128).max(1) as i64
    }

    pub fn label(self) -> String {
        if self.denominator == 1 {
            format!("{} fps", self.numerator)
        } else {
            format!("{:.2} fps", self.as_f64())
        }
    }
}

impl Default for FrameRate {
    fn default() -> Self {
        Self::FPS_30
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
pub struct MediaTime(pub i64);

impl MediaTime {
    pub const ZERO: Self = Self(0);
    #[allow(dead_code)]
    pub const ONE_SECOND: Self = Self(TICKS_PER_SECOND);

    pub const fn from_ticks(ticks: i64) -> Self {
        Self(ticks)
    }

    pub const fn as_ticks(self) -> i64 {
        self.0
    }

    pub fn from_seconds(seconds: f64) -> Self {
        if !seconds.is_finite() {
            return Self::ZERO;
        }
        Self((seconds * TICKS_PER_SECOND_F64).round() as i64)
    }

    pub fn to_seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND_F64
    }

    pub fn from_frame(frame: i64, rate: FrameRate) -> Self {
        Self(frame.saturating_mul(rate.ticks_per_frame()))
    }

    pub fn to_frame_round(self, rate: FrameRate) -> i64 {
        let tpf = rate.ticks_per_frame();
        let rem = self.0.rem_euclid(tpf);
        let floor = self.0.div_euclid(tpf);
        if rem * 2 >= tpf { floor + 1 } else { floor }
    }

    #[allow(dead_code)]
    pub fn to_frame_floor(self, rate: FrameRate) -> i64 {
        self.0.div_euclid(rate.ticks_per_frame())
    }

    pub fn round_to_frame(self, rate: FrameRate) -> Self {
        Self::from_frame(self.to_frame_round(rate), rate)
    }

    pub fn clamp(self, min: Self, max: Self) -> Self {
        Self(self.0.clamp(min.0, max.0))
    }

    pub fn max(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }

    pub fn min(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }

    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }
}

impl Add for MediaTime {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl Sub for MediaTime {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl Neg for MediaTime {
    type Output = Self;
    fn neg(self) -> Self::Output {
        Self(self.0.saturating_neg())
    }
}

impl Mul<i64> for MediaTime {
    type Output = Self;
    fn mul(self, rhs: i64) -> Self::Output {
        Self(self.0.saturating_mul(rhs))
    }
}

impl Div<i64> for MediaTime {
    type Output = Self;
    fn div(self, rhs: i64) -> Self::Output {
        if rhs == 0 { Self::ZERO } else { Self(self.0 / rhs) }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimeCodeFormat {
    MmSs,
    HhMmSs,
    HhMmSsCs,
    HhMmSsFf,
}

pub fn format_timecode(time: MediaTime, format: TimeCodeFormat, rate: FrameRate) -> String {
    let total_ticks = time.as_ticks().max(0) as u64;
    let tps = TICKS_PER_SECOND as u64;
    let total_seconds = total_ticks / tps;
    let hours = total_seconds / SECONDS_PER_HOUR as u64;
    let minutes = (total_seconds % SECONDS_PER_HOUR as u64) / SECONDS_PER_MINUTE as u64;
    let seconds = total_seconds % SECONDS_PER_MINUTE as u64;
    let second_ticks = total_ticks % tps;

    match format {
        TimeCodeFormat::MmSs => format!("{:02}:{:02}", hours * 60 + minutes, seconds),
        TimeCodeFormat::HhMmSs => format!("{:02}:{:02}:{:02}", hours, minutes, seconds),
        TimeCodeFormat::HhMmSsCs => {
            let cs = second_ticks / TICKS_PER_CENTISECOND as u64;
            format!("{:02}:{:02}:{:02}:{:02}", hours, minutes, seconds, cs)
        }
        TimeCodeFormat::HhMmSsFf => {
            let tpf = rate.ticks_per_frame().max(1) as u64;
            let frames = second_ticks / tpf;
            format!("{:02}:{:02}:{:02}:{:02}", hours, minutes, seconds, frames)
        }
    }
}

#[allow(dead_code)]
pub fn parse_timecode(input: &str, rate: FrameRate) -> Option<MediaTime> {
    let parts: Vec<u32> = input
        .trim()
        .split(':')
        .map(|p| p.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;

    match parts.as_slice() {
        [m, s] if *s < 60 => Some(MediaTime::from_ticks(
            (*m as i64 * 60 + *s as i64) * TICKS_PER_SECOND,
        )),
        [h, m, s] if *m < 60 && *s < 60 => Some(MediaTime::from_ticks(
            (*h as i64 * 3600 + *m as i64 * 60 + *s as i64) * TICKS_PER_SECOND,
        )),
        [h, m, s, f] if *m < 60 && *s < 60 => {
            let base = (*h as i64 * 3600 + *m as i64 * 60 + *s as i64) * TICKS_PER_SECOND;
            Some(MediaTime::from_ticks(base) + MediaTime::from_frame(*f as i64, rate))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_and_formats_timecodes() {
        let t = MediaTime::from_seconds(1.5);
        assert_eq!(t.as_ticks(), 180_000);
        assert_eq!(format_timecode(t, TimeCodeFormat::HhMmSsFf, FrameRate::FPS_30), "00:00:01:15");
        assert_eq!(format_timecode(MediaTime::from_seconds(3723.45), TimeCodeFormat::HhMmSsCs, FrameRate::FPS_30), "01:02:03:45");
        assert_eq!(parse_timecode("00:00:01:15", FrameRate::FPS_30), Some(t));
    }

    #[test]
    fn snaps_to_frame() {
        let t = MediaTime::from_seconds(1.26);
        assert_eq!(t.to_frame_round(FrameRate::FPS_30), 38);
    }
}
