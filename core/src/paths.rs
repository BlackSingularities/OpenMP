//! Foldery programu: dane w %APPDATA%\OpenMP, pamięć podręczna w %LOCALAPPDATA%\OpenMP.
//! Pliki danych (ustawienia, listy, statystyki, biblioteka) są skompresowane i zaszyfrowane.

use std::path::{Path, PathBuf};

pub fn data() -> PathBuf {
    let d = dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("OpenMP");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn cache() -> PathBuf {
    let d = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("OpenMP");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Pliki, których nie dało się odczytać przy starcie – ich kopii `.prev` nie wolno nadpisać,
/// bo to ostatnia dobra wersja danych.
static BROKEN: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn is_broken(path: &Path) -> bool {
    BROKEN.lock().map(|b| b.iter().any(|p| p == path)).unwrap_or(false)
}

/// Zapis przez plik tymczasowy – awaria w trakcie nie zostawi uciętego JSON-a.
/// Poprzednia wersja zostaje jako `.prev` – zapasowa kopia na wypadek uszkodzenia pliku.
pub fn write_atomic(path: &Path, bytes: &[u8]) {
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_err() {
        log(&format!("nie udało się zapisać {}", tmp.display()));
        return;
    }
    if path.exists() && !is_broken(path) {
        let _ = std::fs::copy(path, path.with_extension("prev"));
    }
    // Plik bywa chwilowo zablokowany (antywirus, indeksowanie, OneDrive) – kilka prób.
    for i in 0..5 {
        if std::fs::rename(&tmp, path).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(40 * (i + 1)));
    }
    log(&format!("nie udało się podmienić {}", path.display()));
}

/// Odczyt pliku danych jako `T`. Gdy plik jest uszkodzony albo nie pasuje do formatu,
/// próbuje kopii `.prev`; dopiero gdy i ta zawiedzie – wartości domyślne.
pub fn load_from<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    let parse = |p: &Path| read_sealed(p).and_then(|b| serde_json::from_slice::<T>(&b).ok());
    if let Some(v) = parse(path) {
        return v;
    }
    if !path.exists() {
        return T::default();
    }
    log(&format!("uszkodzony plik {} – próba kopii zapasowej", path.display()));
    if let Ok(mut b) = BROKEN.lock() {
        b.push(path.to_path_buf());
    }
    let _ = std::fs::copy(path, path.with_extension("bad"));
    parse(&path.with_extension("prev")).unwrap_or_default()
}

pub fn load_json<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    load_from(&data().join(name))
}

pub fn save_json<T: serde::Serialize>(name: &str, v: &T) {
    write_sealed(&data().join(name), &serde_json::to_vec(v).unwrap_or_default());
}

/// Nagłówek pliku zapisanego przez `seal`: skompresowany (LZ4) i zaszyfrowany (DPAPI).
const MAGIC: &[u8; 4] = b"OMP1";

/// Dane programu na dysku: kompresja LZ4 (szybki odczyt) i szyfrowanie kluczem konta Windows.
pub fn seal(plain: &[u8]) -> Vec<u8> {
    let packed = lz4_flex::compress_prepend_size(plain);
    match dpapi::protect(&packed) {
        Some(enc) => {
            let mut out = MAGIC.to_vec();
            out.extend_from_slice(&enc);
            out
        }
        // Bez szyfrowania (system go nie udostępnia) – zwykły JSON, czytelny dla starszych wersji.
        None => plain.to_vec(),
    }
}

/// Odwrotność `seal`; stary, zwykły JSON przechodzi bez zmian.
pub fn unseal(bytes: &[u8]) -> Option<Vec<u8>> {
    let Some(enc) = bytes.strip_prefix(MAGIC.as_slice()) else { return Some(bytes.to_vec()) };
    let packed = dpapi::unprotect(enc)?;
    lz4_flex::decompress_size_prepended(&packed).ok()
}

/// Odczyt pliku danych. Gdy nie da się go odszyfrować (inne konto, inny komputer), zostaje kopia
/// `.bak`, a program zaczyna od ustawień domyślnych zamiast nadpisać plik bez śladu.
pub fn read_sealed(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let out = unseal(&bytes);
    if out.is_none() {
        let _ = std::fs::copy(path, path.with_extension("bak"));
        log(&format!("nie udało się odczytać {}", path.display()));
    }
    out
}

pub fn write_sealed(path: &Path, plain: &[u8]) {
    write_atomic(path, &seal(plain));
}

const BACKUP_FORMAT: &str = "openmp-backup-1";

/// Kopia danych (ustawienia, listy, statystyki…) w jednym zwykłym pliku JSON. Pliki w folderze
/// danych są zaszyfrowane kluczem konta Windows, więc kopia zapisuje je odszyfrowane – da się ją
/// przenieść na inny komputer. Zwraca liczbę zapisanych plików.
pub fn export_backup(dest: &Path) -> Result<usize, String> {
    let mut files = serde_json::Map::new();
    let dir = std::fs::read_dir(data()).map_err(|e| e.to_string())?;
    for e in dir.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "json") {
            let Some(value) = read_sealed(&p).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
            files.insert(e.file_name().to_string_lossy().into_owned(), value);
        }
    }
    let n = files.len();
    let doc = serde_json::json!({ "format": BACKUP_FORMAT, "version": crate::version(), "files": files });
    std::fs::write(dest, serde_json::to_vec_pretty(&doc).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(n)
}

/// Przywraca kopię z `export_backup` – nadpisuje pliki danych (zaszyfrowane od nowa).
/// Program trzeba potem uruchomić ponownie, bez zapisywania stanu z pamięci.
pub fn import_backup(src: &Path) -> Result<usize, String> {
    let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
    let doc: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if doc["format"] != BACKUP_FORMAT {
        return Err(crate::tr!("This is not an OpenMP backup").to_string());
    }
    let Some(files) = doc["files"].as_object() else { return Err(crate::tr!("This is not an OpenMP backup").to_string()) };
    let mut n = 0;
    for (name, value) in files {
        // Tylko zwykłe nazwy plików .json – bez ścieżek prowadzących poza folder danych.
        let ok = name.ends_with(".json") && !name.contains(['/', '\\', ':']) && !name.starts_with('.');
        if ok {
            write_sealed(&data().join(name), &serde_json::to_vec(value).unwrap_or_default());
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    struct Blob {
        cb: u32,
        pb: *mut u8,
    }

    const UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(din: *const Blob, descr: *const u16, entropy: *const Blob, reserved: *mut c_void, prompt: *mut c_void, flags: u32, dout: *mut Blob) -> i32;
        fn CryptUnprotectData(din: *const Blob, descr: *mut *mut u16, entropy: *const Blob, reserved: *mut c_void, prompt: *mut c_void, flags: u32, dout: *mut Blob) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h: *mut c_void) -> *mut c_void;
    }

    /// Stała „sól” programu – dane innego programu tego samego konta nie odczytają się jako nasze.
    const ENTROPY: &[u8] = b"OpenMP/data/v1";

    fn run(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
        let din = Blob { cb: data.len() as u32, pb: data.as_ptr() as *mut u8 };
        let ent = Blob { cb: ENTROPY.len() as u32, pb: ENTROPY.as_ptr() as *mut u8 };
        let mut dout = Blob { cb: 0, pb: std::ptr::null_mut() };
        let ok = unsafe {
            if encrypt {
                CryptProtectData(&din, std::ptr::null(), &ent, std::ptr::null_mut(), std::ptr::null_mut(), UI_FORBIDDEN, &mut dout)
            } else {
                CryptUnprotectData(&din, std::ptr::null_mut(), &ent, std::ptr::null_mut(), std::ptr::null_mut(), UI_FORBIDDEN, &mut dout)
            }
        };
        if ok == 0 || dout.pb.is_null() {
            return None;
        }
        let out = unsafe { std::slice::from_raw_parts(dout.pb, dout.cb as usize).to_vec() };
        unsafe { LocalFree(dout.pb as *mut c_void) };
        Some(out)
    }

    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        run(data, true)
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        run(data, false)
    }
}

#[cfg(not(windows))]
mod dpapi {
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// Czy ścieżka prowadzi na dysk sieciowy: `\\serwer\udział` albo zmapowaną literę.
pub fn is_remote(path: &Path) -> bool {
    let s = path.to_string_lossy();
    if s.starts_with(r"\\") {
        return !s.starts_with(r"\\?\") || s.starts_with(r"\\?\UNC\");
    }
    let mut c = s.chars();
    match (c.next(), c.next()) {
        (Some(d), Some(':')) if d.is_ascii_alphabetic() => winfs::remote_drive(d),
        _ => false,
    }
}

/// Podmienia `path` gotowym plikiem `new` (ten sam folder): oryginał jest cały aż do podmiany,
/// a data utworzenia, uprawnienia i atrybuty zostają.
pub fn replace_file(path: &Path, new: &Path) -> std::io::Result<()> {
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(new) {
        let _ = f.sync_all();
    }
    if winfs::replace(path, new) {
        return Ok(());
    }
    // Plik otwarty bez zgody na podmianę (np. gra w innym programie) – zapis w miejscu z gotowej kopii.
    std::fs::copy(new, path)?;
    let _ = std::fs::remove_file(new);
    Ok(())
}

#[cfg(windows)]
mod winfs {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn ReplaceFileW(old: *const u16, new: *const u16, backup: *const u16, flags: u32, exclude: *mut c_void, reserved: *mut c_void) -> i32;
    }

    const DRIVE_REMOTE: u32 = 4;
    const IGNORE_MERGE_ERRORS: u32 = 2;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }

    pub fn remote_drive(letter: char) -> bool {
        let root = wide(Path::new(&format!("{letter}:\\")));
        unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
    }

    pub fn replace(old: &Path, new: &Path) -> bool {
        let (o, n) = (wide(old), wide(new));
        unsafe { ReplaceFileW(o.as_ptr(), n.as_ptr(), std::ptr::null(), IGNORE_MERGE_ERRORS, std::ptr::null_mut(), std::ptr::null_mut()) != 0 }
    }
}

#[cfg(not(windows))]
mod winfs {
    use std::path::Path;
    pub fn remote_drive(_: char) -> bool {
        false
    }
    pub fn replace(old: &Path, new: &Path) -> bool {
        std::fs::rename(new, old).is_ok()
    }
}

/// Foldery z rzeczami pobranymi albo wyliczonymi – zawsze da się je odtworzyć.
const CACHES: [&str; 6] = ["thumbs", "covers-thumbs", "covers", "station-icons", "tmdb", "lyrics"];

/// Górna granica pobranych okładek, miniatur, plakatów i tekstów.
pub const CACHE_LIMIT: u64 = 512 << 20;

fn cache_files(root: &Path) -> Vec<(std::time::SystemTime, u64, PathBuf)> {
    let mut v = Vec::new();
    for d in CACHES {
        for e in std::fs::read_dir(root.join(d)).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            // Tytuły filmów wpisane ręcznie to dane użytkownika, nie pamięć podręczna.
            if m.is_file() && e.file_name() != "overrides.json" {
                v.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), e.path()));
            }
        }
    }
    v
}

fn trim(root: &Path, limit: u64) -> u64 {
    let mut files = cache_files(root);
    files.sort();
    let mut left: u64 = files.iter().map(|f| f.1).sum();
    let mut freed = 0;
    for (_, size, p) in files {
        if left <= limit && limit > 0 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            left -= size;
            freed += size;
        }
    }
    freed
}

/// Usuwa najstarsze pobrane pliki ponad `limit` bajtów (0 – wszystkie) i pobrane instalatory
/// poprzednich aktualizacji. Zwraca liczbę zwolnionych bajtów.
pub fn trim_cache(limit: u64) -> u64 {
    let _ = std::fs::remove_dir_all(cache().join("update"));
    trim(&cache(), limit)
}

/// Dziennik programu (awarie, zamknięcie) w %LOCALAPPDATA%\OpenMP\openmp.log – ostatnie ~256 KB.
pub fn log(msg: &str) {
    use std::io::Write;
    let path = cache().join("openmp.log");
    if std::fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "[{t}] [{}] {msg}", std::process::id());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udzialy_sieciowe() {
        assert!(is_remote(Path::new(r"\\nas\muzyka\a.flac")));
        assert!(is_remote(Path::new(r"\\?\UNC\nas\muzyka\a.flac")));
        assert!(!is_remote(Path::new(r"\\?\C:\a.flac")));
        assert!(!is_remote(Path::new("a.flac")));
    }

    #[test]
    fn pamiec_podreczna_ma_granice() {
        let root = std::env::temp_dir().join(format!("openmp-cache-{}", std::process::id()));
        let dir = root.join("tmdb");
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a.jpg", "b.jpg", "c.jpg", "overrides.json"] {
            std::fs::write(dir.join(n), [0u8; 100]).unwrap();
        }
        assert_eq!(trim(&root, 250), 100);
        assert_eq!(trim(&root, 0), 200);
        let left = dir.join("overrides.json").exists();
        let _ = std::fs::remove_dir_all(&root);
        assert!(left);
    }

    #[test]
    fn podmiana_pliku() {
        let dir = std::env::temp_dir().join(format!("openmp-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.mp3"), dir.join("a.tmp"));
        std::fs::write(&a, b"stary").unwrap();
        std::fs::write(&b, b"nowy").unwrap();
        replace_file(&a, &b).unwrap();
        let got = (std::fs::read(&a).unwrap(), b.exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, (b"nowy".to_vec(), false));
    }
}
