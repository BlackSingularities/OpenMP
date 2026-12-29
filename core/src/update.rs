//! Aktualizacje z portfolio redzikowski.com – serwer podaje wydania w formacie GitHub API,
//! więc program nie potrzebuje żadnego klucza.
//!
//! Wydanie zawiera `OpenMP-Setup-<wersja>.exe` i `SHA256SUMS.txt`. Instalator pobieramy do
//! pamięci podręcznej, sprawdzamy sumę i uruchamiamy po cichu – sam zamyka i uruchamia program.

use std::io::{Read, Write};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

const FEED: &str = "https://redzikowski.com/api/releases/repos/BlackSingularities/OpenMP/releases/latest";
/// Drugie, niezależne źródło sumy kontrolnej: to samo wydanie na GitHubie, gdzie powstaje instalator.
/// Podmiana aktualizacji wymagałaby przejęcia obu serwerów naraz.
const GITHUB: &str = "https://github.com/BlackSingularities/OpenMP/releases/download";
const UA: &str = "OpenMP";

fn get(url: &str, accept: &str) -> Result<ureq::Response, String> {
    ureq::get(url)
        .set("User-Agent", UA)
        .set("Accept", accept)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => crate::tr!("No releases to download").to_string(),
            e => e.to_string(),
        })
}

/// Duży plik: ograniczony czas łączenia i ciszy na łączu, ale nie całego pobierania – 50 MB na
/// wolnym łączu trwa kilka minut.
fn get_large(url: &str) -> Result<ureq::Response, String> {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(20))
        .timeout_read(std::time::Duration::from_secs(60))
        .build()
        .get(url)
        .set("User-Agent", UA)
        .set("Accept", "application/octet-stream")
        .call()
        .map_err(|e| e.to_string())
}

/// Suma SHA-256 pliku `name` z treści SHA256SUMS.txt.
pub(crate) fn sum_of(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (hash, file) = l.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name && hash.len() == 64).then(|| hash.to_lowercase())
    })
}

/// Numer wydania trafia do adresu i nazwy pliku, więc tylko cyfry i kropki.
fn valid_version(v: &str) -> bool {
    !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    asset: String,
    name: String,
    sums: Option<String>,
}

fn parse(v: &str) -> Vec<u64> {
    v.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn newer(a: &str, b: &str) -> bool {
    parse(a) > parse(b)
}

/// Najnowsze wydanie, jeśli nowsze od tej wersji.
pub fn check() -> Result<Option<Release>, String> {
    let r: serde_json::Value = get(FEED, "application/json")?.into_json().map_err(|e| e.to_string())?;
    let version = r["tag_name"].as_str().unwrap_or_default().trim_start_matches('v').to_string();
    if !valid_version(&version) || !newer(&version, crate::version()) {
        return Ok(None);
    }
    let assets = r["assets"].as_array().cloned().unwrap_or_default();
    let find = |pred: &dyn Fn(&str) -> bool| assets.iter().find(|a| a["name"].as_str().is_some_and(|n| pred(&n.to_lowercase()))).cloned();
    // Dokładna nazwa – to z niej powstaje ścieżka pobranego pliku.
    let name = format!("OpenMP-Setup-{version}.exe");
    let Some(exe) = find(&|n| n == name.to_lowercase()) else { return Ok(None) };
    Ok(Some(Release {
        version,
        notes: String::new(),
        asset: exe["browser_download_url"].as_str().unwrap_or_default().to_string(),
        name,
        sums: find(&|n| n == "sha256sums.txt").and_then(|a| a["browser_download_url"].as_str().map(str::to_string)),
    }))
}

/// Pobiera instalator i sprawdza sumę SHA-256. `progress(pobrane, całość)`.
pub fn download(rel: &Release, progress: impl Fn(u64, u64)) -> Result<PathBuf, String> {
    let expected = match &rel.sums {
        Some(url) => get(url, "application/octet-stream")?
            .into_string()
            .map_err(|e| e.to_string())
            .map(|t| sum_of(&t, &rel.name))?,
        None => None,
    };
    let expected = expected.ok_or(crate::tr!("The release has no installer checksum"))?;
    let github = get(&format!("{GITHUB}/v{}/SHA256SUMS.txt", rel.version), "application/octet-stream")
        .and_then(|r| r.into_string().map_err(|e| e.to_string()))
        .map_err(|e| crate::tr!("Could not confirm the update on GitHub: {}", e))?;
    if sum_of(&github, &rel.name).as_ref() != Some(&expected) {
        return Err(crate::tr!("The update differs from the release on GitHub – update aborted").into());
    }
    let resp = get_large(&rel.asset)?;
    let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let folder = crate::paths::cache().join("update");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(&rel.name);
    let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut rd = resp.into_reader();
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        h.update(&buf[..n]);
        done += n as u64;
        progress(done, total.max(done));
    }
    drop(f);
    if format!("{:x}", h.finalize()) != expected {
        let _ = std::fs::remove_file(&path);
        return Err(crate::tr!("The downloaded file's checksum does not match – update aborted").into());
    }
    Ok(path)
}

/// Uruchamia instalator po cichu; on zamyka OpenMP, podmienia pliki i uruchamia program ponownie.
pub fn apply(setup: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(setup)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Program zainstalowany instalatorem (aktualizacja możliwa) czy przenośny.
pub fn installed() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("unins000.exe").exists())).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suma_z_listy() {
        let h = "2c33f858369a5cd89d1b5a060b9b01ee09121c7484a5c2a06c5099a5d3d67675";
        let text = format!("{h}  OpenMP-Setup-2.3.5.exe\r\n");
        assert_eq!(sum_of(&text, "OpenMP-Setup-2.3.5.exe").as_deref(), Some(h));
        assert_eq!(sum_of(&text, "Setup-2.3.5.exe"), None);
        assert_eq!(sum_of("abc  OpenMP-Setup-2.3.5.exe", "OpenMP-Setup-2.3.5.exe"), None);
    }

    #[test]
    fn numery_wersji() {
        assert!(newer("2.3.10", "2.3.9") && !newer("2.3.5", "2.3.5"));
        assert!(valid_version("2.3.6"));
        assert!(!valid_version("") && !valid_version("../2.3.6") && !valid_version("2.3.6-rc1"));
    }
}
