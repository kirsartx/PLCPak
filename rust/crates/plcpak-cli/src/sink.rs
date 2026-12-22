use std::sync::Mutex;

use plcpak_core::events::{Progress, Sink};

pub struct CliSink {
    json: bool,
    logs: Mutex<Vec<String>>,
    last: Mutex<Option<u8>>,
}

impl CliSink {
    pub fn new(json: bool) -> Self {
        Self {
            json,
            logs: Mutex::new(Vec::new()),
            last: Mutex::new(None),
        }
    }

    pub fn take_logs(&self) -> Vec<String> {
        std::mem::take(&mut *self.logs.lock().unwrap())
    }
}

impl Sink for CliSink {
    fn log(&self, line: &str) {
        if self.json {
            self.logs.lock().unwrap().push(line.to_string());
        } else if line.starts_with("[错误]") {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    }

    fn progress(&self, progress: Progress) {
        if self.json {
            return;
        }
        let mut last = self.last.lock().unwrap();
        let show = match *last {
            None => true,
            Some(prev) => {
                (progress.percent == 100 && prev != 100)
                    || progress.percent >= prev.saturating_add(10)
                    || progress.percent < prev
            }
        };
        if show {
            *last = Some(progress.percent);
            println!("  进度 {}", progress.summary());
        }
    }
}
