//! Which model file each language needs, and downloading it.

use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize, Serialize)]
pub struct Catalog {
    revision: String,
    vad: Pack,
    pub packs: Vec<Pack>,
    pub languages: Vec<Language>,
}

#[derive(Deserialize, Serialize)]
pub struct Pack {
    file: String,
    pub size: u64,
    sha256: String,
}

#[derive(Deserialize, Serialize)]
pub struct Language {
    pub code: String,
    pub name: String,
    pub pack: usize,
    /// Telegram's published error rate (FLEURS, %), by word or by character.
    rate: Option<f64>,
    metric: Option<String>,
}

/// Built by scripts/catalog.py.
pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| serde_json::from_str(include_str!("../catalog.json")).expect("catalog.json"));

/// Where the models that came with the app are (English and the voice detector; see scripts/model.mjs).
pub static BUNDLED: OnceLock<PathBuf> = OnceLock::new();

impl Catalog {
    pub fn language(&self, code: &str) -> Option<&Language> {
        self.languages.iter().find(|l| l.code == code)
    }

    /// The unpacked files a pack runs from: the recognizer and the voice detector.
    pub fn paths(&self, dir: &Path, pack: usize) -> [PathBuf; 2] {
        [&self.packs[pack], &self.vad].map(|p| self.path(dir, p))
    }

    fn path(&self, dir: &Path, p: &Pack) -> PathBuf {
        // one folder per model release, so an app update never loads an older file
        bundled(p).unwrap_or_else(|| dir.join(&self.revision[..8]).join(p.name()))
    }

    /// What each pack takes up on the disk, if it is here; 0 for those that came with the app, which stay.
    pub fn disk(&self, dir: &Path) -> Vec<Option<u64>> {
        self.packs.iter().map(|p| if bundled(p).is_some() { Some(0) } else { self.path(dir, p).metadata().ok().map(|m| m.len()) }).collect()
    }

    /// Deletes a downloaded pack. The voice detector stays: it is small, and every pack needs it.
    pub fn delete(&self, dir: &Path, pack: usize) -> Result<(), String> {
        let p = &self.packs[pack];
        if bundled(p).is_some() {
            return Err("This model came with the app.".into());
        }
        fs::remove_file(self.path(dir, p)).map_err(|e| format!("The model could not be deleted: {e}"))
    }

    /// Bytes to download for a pack.
    pub fn download_size(&self, dir: &Path, pack: usize) -> u64 {
        [&self.packs[pack], &self.vad].iter().filter(|p| !self.path(dir, p).exists()).map(|p| p.size).sum()
    }

    /// Downloads, verifies and unpacks what `pack` is missing. `progress`: from 0 to 1.
    pub fn download(&self, dir: &Path, pack: usize, progress: impl Fn(f32)) -> Result<(), String> {
        let (total, mut done) = (self.download_size(dir, pack).max(1), 0u64);
        for p in [&self.vad, &self.packs[pack]] {
            let to = self.path(dir, p);
            if to.exists() {
                continue;
            }
            let url = format!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/{}/models/{}", self.revision, p.file);
            fetch(&url, p, &to, |n| {
                done += n;
                progress(done as f32 / total as f32)
            })?;
        }
        Ok(())
    }
}

impl Pack {
    fn name(&self) -> &str {
        self.file.trim_end_matches(".gz")
    }
}

fn bundled(p: &Pack) -> Option<PathBuf> {
    BUNDLED.get().map(|d| d.join(p.name())).filter(|b| b.exists())
}

fn fetch(url: &str, p: &Pack, to: &Path, mut got: impl FnMut(u64)) -> Result<(), String> {
    let disk = |e: io::Error| format!("The model could not be saved: {e}");
    let net = |e: String| format!("The download stopped: {e}. Check your connection and try again.");
    let (gz, tmp) = (to.with_extension("gz.part"), to.with_extension("part"));
    fs::create_dir_all(to.parent().unwrap()).map_err(disk)?;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(3600)))
        .build()
        .into();
    let mut body = agent.get(url).call().map_err(|e| net(e.to_string()))?.into_body().into_reader();
    let (mut file, mut hash, mut buf) = (File::create(&gz).map_err(disk)?, Sha256::new(), vec![0; 1 << 16]);
    loop {
        let n = body.read(&mut buf).map_err(|e| net(e.to_string()))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(disk)?;
        got(n as u64);
    }
    drop(file);
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if hex != p.sha256 {
        let _ = fs::remove_file(&gz);
        return Err("The downloaded model is damaged. Try the download again.".into());
    }
    let mut from = flate2::read::GzDecoder::new(BufReader::new(File::open(&gz).map_err(disk)?));
    io::copy(&mut from, &mut File::create(&tmp).map_err(disk)?).map_err(disk)?;
    fs::rename(&tmp, to).map_err(disk)?;
    let _ = fs::remove_file(&gz);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_complete() {
        let c = &*CATALOG;
        assert!(c.language("en").is_some() && c.languages.len() > 75);
        assert!(c.languages.iter().all(|l| l.pack < c.packs.len()));
        assert!(c.packs.iter().chain([&c.vad]).all(|p| p.sha256.len() == 64 && p.size > 0 && p.file.ends_with(".gz")));
    }

    #[test]
    fn deletes_only_the_pack() {
        let c = &*CATALOG;
        let dir = std::env::temp_dir().join(format!("tinydictation-test-{}", std::process::id()));
        for p in [&c.packs[0], &c.packs[1], &c.vad] {
            let f = c.path(&dir, p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, b"12345").unwrap();
        }
        assert_eq!(c.disk(&dir)[..3], [Some(5), Some(5), None]);
        c.delete(&dir, 0).unwrap();
        assert_eq!(c.disk(&dir)[..3], [None, Some(5), None]);
        assert!(c.path(&dir, &c.vad).exists());
        assert!(c.delete(&dir, 0).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
