use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let v = self.next().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
}

const WORDS: &[&str] = &[
    "the", "game", "save", "level", "player", "item", "勇者", "魔王", "对话", "剧情", "背景",
    "音效", "data", "script", "event", "map",
];

fn write_text(path: &Path, len: usize, rng: &mut Rng) -> Result<()> {
    let mut w = BufWriter::new(fs::File::create(path)?);
    let mut written = 0;
    while written < len {
        let word = WORDS[rng.below(WORDS.len() as u64) as usize];
        w.write_all(word.as_bytes())?;
        w.write_all(b" ")?;
        written += word.len() + 1;
    }
    Ok(())
}

fn write_random(path: &Path, len: usize, rng: &mut Rng) -> Result<()> {
    let mut w = BufWriter::new(fs::File::create(path)?);
    let mut buf = vec![0u8; 1 << 20];
    let mut left = len;
    while left > 0 {
        let n = left.min(buf.len());
        rng.fill(&mut buf[..n]);
        w.write_all(&buf[..n])?;
        left -= n;
    }
    Ok(())
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

/// S1：约 `files` 个文件、总量约 `total_mb` MB 的游戏目录；在数据目录写 20 个样本与一个样本目录，
/// 并在 S1 中植入 100 个样本副本、200 个同名同大小的诱饵和 10 个样本目录。
fn s1(out: &Path, data: &Path, files: usize, total_mb: usize) -> Result<()> {
    let mut rng = Rng(0x5eed_0001);
    let samples = data.join("AD-Samples");
    fs::create_dir_all(&samples)?;
    let mut sample_files = Vec::new();
    for i in 0..20 {
        let path = samples.join(format!("广告说明{i:02}.txt"));
        let len = 4096 + rng.below(2 * 1024 * 1024) as usize;
        write_random(&path, len, &mut rng)?;
        sample_files.push(path);
    }
    let folder = samples.join("老王论坛下载");
    fs::create_dir_all(&folder)?;
    write_random(&folder.join("请先阅读.url"), 512, &mut rng)?;
    let mut manifest_files = Vec::new();
    for path in sample_files
        .iter()
        .chain([folder.join("请先阅读.url")].iter())
    {
        let bytes = fs::read(path)?;
        manifest_files.push(serde_json::json!({
            "name": path.file_name().unwrap().to_string_lossy(),
            "sha256": hex::encode(Sha256::digest(&bytes)),
            "size": bytes.len(),
        }));
    }
    let manifest =
        serde_json::json!({ "version": 1, "folders": ["老王论坛下载"], "files": manifest_files });
    fs::write(
        samples.join("ad-manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;

    fs::create_dir_all(out)?;
    let avg = (total_mb * 1024 * 1024) / files.max(1);
    for i in 0..files {
        let dir = out
            .join(format!("d{:03}", i % 400))
            .join(format!("s{:02}", i % 23));
        fs::create_dir_all(&dir)?;
        let len = (avg / 2 + rng.below(avg as u64) as usize).max(16);
        let path = dir.join(format!("f{i:06}.dat"));
        if i % 3 == 0 {
            write_text(&path, len, &mut rng)?
        } else {
            write_random(&path, len, &mut rng)?
        }
    }
    for i in 0..100 {
        let src = &sample_files[i % sample_files.len()];
        let dir = out
            .join(format!("d{:03}", rng.below(400)))
            .join(format!("extra{i:03}"));
        fs::create_dir_all(&dir)?;
        fs::copy(src, dir.join(src.file_name().unwrap()))?;
    }
    for i in 0..200 {
        let src = &sample_files[i % sample_files.len()];
        let len = fs::metadata(src)?.len() as usize;
        let dir = out
            .join(format!("d{:03}", rng.below(400)))
            .join(format!("decoy{i:03}"));
        fs::create_dir_all(&dir)?;
        write_random(&dir.join(src.file_name().unwrap()), len, &mut rng)?;
    }
    for i in 0..10 {
        let dir = out.join(format!("d{:03}", i * 37)).join("老王论坛下载");
        fs::create_dir_all(&dir)?;
        fs::copy(folder.join("请先阅读.url"), dir.join("请先阅读.url"))?;
    }
    fs::write(
        data.join("compress-config.json"),
        r#"{ "UseRecycleBin": false, "AdConfirmThreshold": 1000000, "UseScanCache": true }"#,
    )?;
    Ok(())
}

/// S2：`gb` GB，64 MB 一个文件，一半随机、一半文本。
fn s2(out: &Path, gb: usize) -> Result<()> {
    let mut rng = Rng(0x5eed_0002);
    fs::create_dir_all(out)?;
    let count = gb * 16;
    for i in 0..count {
        let path = out.join(format!("pack{i:04}.bin"));
        if i % 2 == 0 {
            write_random(&path, 64 << 20, &mut rng)?
        } else {
            write_text(&path, 64 << 20, &mut rng)?
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = PathBuf::from(arg(&args, "--out").context("需要 --out")?);
    match args.first().map(String::as_str) {
        Some("s1") => {
            let data = PathBuf::from(arg(&args, "--data").context("需要 --data")?);
            let files = arg(&args, "--files")
                .map(|v| v.parse())
                .transpose()?
                .unwrap_or(30_000);
            let total_mb = arg(&args, "--total-mb")
                .map(|v| v.parse())
                .transpose()?
                .unwrap_or(2048);
            s1(&out, &data, files, total_mb)
        }
        Some("s2") => s2(
            &out,
            arg(&args, "--gb")
                .map(|v| v.parse())
                .transpose()?
                .unwrap_or(10),
        ),
        _ => bail!(
            "用法: plcpak-benchgen s1 --out <dir> --data <data> [--files N] [--total-mb M] | s2 --out <dir> [--gb G]"
        ),
    }
}
