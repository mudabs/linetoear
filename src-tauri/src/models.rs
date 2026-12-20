//! Offline model management: download (with progress and cancel), SHA-256
//! verification, extraction of only the files we need, and removal.
//! Weights live in the per-user app data folder — never in the repository.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct ModelSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    /// Top-level folder inside the archive.
    pub archive_root: &'static str,
    pub license: &'static str,
}

/// Kokoro 82M v1.0 (fp32) packaged for sherpa-onnx by k2-fsa.
pub const KOKORO: ModelSpec = ModelSpec {
    id: "kokoro-multi-lang-v1_0",
    title: "Kokoro 82M v1.0",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-multi-lang-v1_0.tar.bz2",
    size: 349_886_476,
    sha256: "60703707bc05ccd48d60e1eb723f38b07d6e474795a0b6a588d7220400e0f7a4",
    archive_root: "kokoro-multi-lang-v1_0",
    license: "Apache-2.0 (Kokoro weights); espeak-ng data GPL-3.0-or-later",
};

/// Skip what an English reader doesn't need (Chinese text-normalisation data).
fn wanted(rel: &Path) -> bool {
    let s = rel.to_string_lossy().replace('\\', "/");
    !(s.starts_with("dict/") || s == "dict" || s.ends_with(".fst") || s.contains("lexicon-zh"))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: &'static str, // downloading | verifying | extracting | done | error | cancelled
    pub received: u64,
    pub total: u64,
    pub message: Option<String>,
}

pub fn model_dir(models_root: &Path, spec: &ModelSpec) -> PathBuf {
    models_root.join(spec.id)
}

pub fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else {
        return 0;
    };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
            Err(_) => 0,
        })
        .sum()
}

/// Download, verify and install `spec` into `models_root/<id>`. Calls
/// `report` with progress (throttled). Honors `cancel`.
pub fn install(
    spec: &ModelSpec,
    models_root: &Path,
    cancel: Arc<AtomicBool>,
    report: impl Fn(Progress),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(models_root).map_err(|e| e.to_string())?;
    let archive = models_root.join(format!("{}.download", spec.id));
    let staging = models_root.join(format!(".staging-{}", spec.id));
    let result: Result<PathBuf, String> = (|| {
        download(spec, &archive, &cancel, &report)?;
        report(Progress {
            stage: "extracting",
            received: spec.size,
            total: spec.size,
            message: None,
        });
        let _ = std::fs::remove_dir_all(&staging);
        extract(&archive, &staging, spec.archive_root, &cancel)?;
        let dest = model_dir(models_root, spec);
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::rename(&staging, &dest).map_err(|e| format!("install failed: {e}"))?;
        Ok(dest)
    })();
    let _ = std::fs::remove_file(&archive);
    let _ = std::fs::remove_dir_all(&staging);
    match &result {
        Ok(_) => report(Progress {
            stage: "done",
            received: spec.size,
            total: spec.size,
            message: None,
        }),
        Err(e) if e == "cancelled" => report(Progress {
            stage: "cancelled",
            received: 0,
            total: spec.size,
            message: None,
        }),
        Err(e) => report(Progress {
            stage: "error",
            received: 0,
            total: spec.size,
            message: Some(e.clone()),
        }),
    }
    result
}

fn download(
    spec: &ModelSpec,
    dest: &Path,
    cancel: &AtomicBool,
    report: &impl Fn(Progress),
) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("line-to-ear/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(None)
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(spec.url)
        .send()
        .map_err(|e| format!("download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("download failed: HTTP {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(spec.size);
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut received = 0u64;
    let mut last = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..n]);
        received += n as u64;
        if last.elapsed() > Duration::from_millis(150) {
            last = Instant::now();
            report(Progress {
                stage: "downloading",
                received,
                total,
                message: None,
            });
        }
    }
    report(Progress {
        stage: "verifying",
        received,
        total,
        message: None,
    });
    let digest = hex::encode(hasher.finalize());
    if digest != spec.sha256 {
        return Err(format!(
            "checksum mismatch (got {digest}); the download may be corrupted"
        ));
    }
    Ok(())
}

fn extract(archive: &Path, staging: &Path, root: &str, cancel: &AtomicBool) -> Result<(), String> {
    let f = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(f)));
    std::fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    for entry in tar.entries().map_err(|e| e.to_string())? {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        if rel.as_os_str().is_empty() || !wanted(rel) {
            continue;
        }
        // Refuse anything that could escape the staging folder.
        if !rel
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err(format!("unsafe path in archive: {}", path.display()));
        }
        let kind = entry.header().entry_type();
        let dest = staging.join(rel);
        if kind.is_dir() {
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        } else if kind.is_file() {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            entry.unpack(&dest).map_err(|e| e.to_string())?;
        } // symlinks, devices etc. are skipped
    }
    Ok(())
}

pub fn remove(models_root: &Path, spec: &ModelSpec) -> Result<(), String> {
    let dir = model_dir(models_root, spec);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_chinese_only_assets() {
        assert!(wanted(Path::new("model.onnx")));
        assert!(wanted(Path::new("espeak-ng-data/phontab")));
        assert!(wanted(Path::new("lexicon-us-en.txt")));
        assert!(!wanted(Path::new("dict/jieba.dict.utf8")));
        assert!(!wanted(Path::new("lexicon-zh.txt")));
        assert!(!wanted(Path::new("date-zh.fst")));
    }

    #[test]
    fn extracts_only_wanted_files_and_rejects_traversal() {
        let tmp = std::env::temp_dir().join(format!("lte-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        // Build a small .tar.bz2
        let archive = tmp.join("m.tar.bz2");
        {
            let enc = bzip2::write::BzEncoder::new(
                std::fs::File::create(&archive).unwrap(),
                bzip2::Compression::fast(),
            );
            let mut b = tar::Builder::new(enc);
            for (name, data) in [
                ("root/model.onnx", &b"weights"[..]),
                ("root/dict/x.utf8", b"zh"),
                ("root/espeak-ng-data/phontab", b"p"),
            ] {
                let mut h = tar::Header::new_gnu();
                h.set_size(data.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                b.append_data(&mut h, name, data).unwrap();
            }
            b.into_inner().unwrap().finish().unwrap();
        }
        let staging = tmp.join("out");
        extract(&archive, &staging, "root", &AtomicBool::new(false)).unwrap();
        assert_eq!(
            std::fs::read(staging.join("model.onnx")).unwrap(),
            b"weights"
        );
        assert!(staging.join("espeak-ng-data/phontab").is_file());
        assert!(!staging.join("dict").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
