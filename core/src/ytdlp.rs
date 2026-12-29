//! yt-dlp do linków z serwisów wideo: z systemu (PATH) albo własna kopia w pamięci podręcznej.
//! Pobierana dopiero, gdy jest potrzebna – mpv nie otworzył linku, a ustawienie na to pozwala.

use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use sha2::{Digest, Sha256};

const BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
/// Serwisy wideo często się zmieniają – starsza kopia zwykle przestaje działać.
const MAX_AGE: Duration = Duration::from_secs(7 * 86_400);

fn in_path() -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("yt-dlp.exe").exists()))
}

fn own() -> PathBuf {
    crate::paths::cache().join("yt-dlp.exe")
}

/// Własna kopia, gdy jest i gdy nie ma yt-dlp w systemie (systemowe mpv znajduje samo).
pub fn path() -> Option<PathBuf> {
    (!in_path() && own().exists()).then(own)
}

/// Czy pobranie (nowszej) kopii może pomóc: nie ma jej w systemie, a własnej brak albo jest stara.
pub fn outdated() -> bool {
    !in_path() && std::fs::metadata(own()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e > MAX_AGE)
}

fn fetch(name: &str, limit: u64) -> Result<Vec<u8>, String> {
    let resp = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .build()
        .get(&format!("{BASE}/{name}"))
        .set("User-Agent", "OpenMP")
        .call()
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    resp.into_reader().take(limit).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

/// Pobiera najnowsze oficjalne wydanie i sprawdza sumę SHA-256 z listy tego wydania (blokujące).
pub fn install() -> Result<(), String> {
    let sums = String::from_utf8(fetch("SHA2-256SUMS", 1 << 20)?).map_err(|e| e.to_string())?;
    let exe = fetch("yt-dlp.exe", 64 << 20)?;
    if crate::update::sum_of(&sums, "yt-dlp.exe") != Some(format!("{:x}", Sha256::digest(&exe))) {
        return Err(crate::tr!("The downloaded file's checksum does not match").into());
    }
    let tmp = own().with_extension("tmp");
    std::fs::write(&tmp, &exe).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, own()).map_err(|e| e.to_string())
}
