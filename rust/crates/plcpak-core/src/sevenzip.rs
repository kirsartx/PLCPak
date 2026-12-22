use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::cancel::{CancelToken, Cancelled};
use crate::events::{NullSink, ProgressMeter, Sink};
use crate::paths::AppPaths;

#[derive(Debug, Clone)]
pub struct RunResult {
    pub exit_code: i32,
    pub output: String,
}

#[derive(Debug)]
pub enum RunError {
    Cancelled,
    Spawn(io::Error),
}

pub fn find(paths: &AppPaths) -> Option<PathBuf> {
    paths
        .seven_zip_search_paths()
        .into_iter()
        .find(|p| p.is_file())
}

pub fn parse_percent(segment: &str) -> Option<u8> {
    let trimmed = segment.trim_start();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || !trimmed[digits.len()..].starts_with('%') {
        return None;
    }
    digits.parse::<u8>().ok().filter(|p| *p <= 100)
}

pub fn split_segments(bytes: &[u8], pending: &mut Vec<u8>) -> Vec<String> {
    let mut segments = Vec::new();
    for &byte in bytes {
        if byte == b'\r' || byte == b'\n' || byte == 0x08 {
            if !pending.is_empty() {
                segments.push(String::from_utf8_lossy(pending).into_owned());
                pending.clear();
            }
        } else {
            pending.push(byte);
        }
    }
    segments
}

fn pump(mut reader: impl Read, tx: Sender<String>) {
    let mut buf = [0u8; 8192];
    let mut pending = Vec::new();
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                for segment in split_segments(&buf[..n], &mut pending) {
                    if tx.send(segment).is_err() {
                        return;
                    }
                }
            }
        }
    }
    if !pending.is_empty() {
        let _ = tx.send(String::from_utf8_lossy(&pending).into_owned());
    }
}

fn handle_segment(
    segment: &str,
    sink: &dyn Sink,
    meter: Option<&mut ProgressMeter>,
    output: &mut String,
) {
    if let Some(percent) = parse_percent(segment) {
        if let Some(progress) = meter.and_then(|m| m.update(percent)) {
            sink.progress(progress);
        }
        return;
    }
    output.push_str(segment);
    output.push('\n');
    let lower = segment.to_lowercase();
    if lower.contains("everything is ok") || lower.contains("error") || lower.contains("warning") {
        sink.log(segment.trim());
    }
}

pub fn run(
    exe: &Path,
    args: &[OsString],
    sink: &dyn Sink,
    mut meter: Option<&mut ProgressMeter>,
    cancel: &CancelToken,
) -> Result<RunResult, RunError> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = exe.parent().filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(RunError::Spawn)?;

    let (tx, rx) = mpsc::channel::<String>();
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let tx = tx.clone();
        readers.push(thread::spawn(move || pump(stdout, tx)));
    }
    if let Some(stderr) = child.stderr.take() {
        let tx = tx.clone();
        readers.push(thread::spawn(move || pump(stderr, tx)));
    }
    drop(tx);

    let mut output = String::new();
    loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            for reader in readers {
                let _ = reader.join();
            }
            return Err(RunError::Cancelled);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(segment) => handle_segment(&segment, sink, meter.as_deref_mut(), &mut output),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    for reader in readers {
        let _ = reader.join();
    }
    let status = child.wait().map_err(RunError::Spawn)?;
    Ok(RunResult {
        exit_code: status.code().unwrap_or(-1),
        output,
    })
}

pub fn test_integrity(exe: &Path, archive: &Path, cancel: &CancelToken) -> Result<bool, Cancelled> {
    let args: Vec<OsString> = vec![
        "t".into(),
        archive.into(),
        "-sccUTF-8".into(),
        "-bsp0".into(),
    ];
    match run(exe, &args, &NullSink, None, cancel) {
        Ok(result) => Ok(result.exit_code == 0),
        Err(RunError::Cancelled) => Err(Cancelled),
        Err(RunError::Spawn(_)) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_leading_percent_only() {
        assert_eq!(parse_percent(" 45% 12 + big.bin"), Some(45));
        assert_eq!(parse_percent("100%"), Some(100));
        assert_eq!(parse_percent("  7%"), Some(7));
        assert_eq!(parse_percent("Everything is Ok"), None);
        assert_eq!(parse_percent("file 50%.txt"), None);
        assert_eq!(parse_percent("250%"), None);
    }

    #[test]
    fn splits_on_cr_lf_and_backspace_across_chunks() {
        let mut pending = Vec::new();
        let first = split_segments(b"  3%\x08\x08\x08\x08 10", &mut pending);
        assert_eq!(first, vec!["  3%".to_string()]);
        let second = split_segments(b"%\rEverything is Ok\r\n", &mut pending);
        assert_eq!(
            second,
            vec![" 10%".to_string(), "Everything is Ok".to_string()]
        );
        assert!(pending.is_empty());
    }
}
