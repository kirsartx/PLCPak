use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub percent: u8,
    pub bytes_per_sec: Option<f64>,
    pub eta_secs: Option<u64>,
}

pub trait Sink: Send + Sync {
    fn log(&self, line: &str);
    fn progress(&self, progress: Progress);
}

pub struct NullSink;

impl Sink for NullSink {
    fn log(&self, _line: &str) {}
    fn progress(&self, _progress: Progress) {}
}

impl Progress {
    pub fn summary(&self) -> String {
        let mut text = format!("{}%", self.percent);
        if let Some(rate) = self.bytes_per_sec {
            text.push_str(&format!("  {:.1} MB/s", rate / 1_048_576.0));
        }
        if let Some(eta) = self.eta_secs {
            text.push_str(&format!("  剩余 {}", format_hms(eta)));
        }
        text
    }
}

pub fn format_hms(secs: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

pub struct ProgressMeter {
    total: u64,
    start: Instant,
    last: Option<u8>,
}

impl ProgressMeter {
    pub fn new(total_bytes: u64) -> Self {
        Self {
            total: total_bytes,
            start: Instant::now(),
            last: None,
        }
    }

    pub fn update(&mut self, percent: u8) -> Option<Progress> {
        let percent = percent.min(100);
        if self.last == Some(percent) {
            return None;
        }
        self.last = Some(percent);
        let elapsed = self.start.elapsed().as_secs_f64();
        let done = self.total as f64 * f64::from(percent) / 100.0;
        let bytes_per_sec = (elapsed > 0.5 && done > 0.0).then(|| done / elapsed);
        let eta_secs = bytes_per_sec
            .filter(|_| percent > 0 && percent < 100)
            .map(|rate| ((self.total as f64 - done) / rate) as u64);
        Some(Progress {
            percent,
            bytes_per_sec,
            eta_secs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_reports_each_new_percent_once() {
        let mut meter = ProgressMeter::new(1000);
        assert_eq!(meter.update(0).map(|p| p.percent), Some(0));
        assert!(meter.update(0).is_none());
        assert_eq!(meter.update(50).map(|p| p.percent), Some(50));
        assert_eq!(meter.update(150).map(|p| p.percent), Some(100));
    }

    #[test]
    fn summary_includes_rate_and_eta_when_known() {
        let p = Progress {
            percent: 45,
            bytes_per_sec: Some(10.0 * 1_048_576.0),
            eta_secs: Some(80),
        };
        assert_eq!(p.summary(), "45%  10.0 MB/s  剩余 00:01:20");
        let bare = Progress {
            percent: 3,
            bytes_per_sec: None,
            eta_secs: None,
        };
        assert_eq!(bare.summary(), "3%");
    }

    #[test]
    fn hms_formats_hours() {
        assert_eq!(format_hms(3_725), "01:02:05");
    }
}
