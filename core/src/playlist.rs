//! Listy odtwarzania: zapis w folderze danych, import M3U/M3U8/PLS/XSPF/CUE i eksport M3U8.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::meta::{self, TrackInfo};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub items: Vec<TrackInfo>,
    /// Pozycja bieżącego utworu (do wznowienia po uruchomieniu).
    pub current: Option<usize>,
    /// Lista „inteligentna” – odświeżana z biblioteki według reguły.
    pub smart: Option<String>,
}

impl Playlist {
    pub fn total(&self) -> f64 {
        self.items.iter().map(|t| t.duration).sum()
    }
}

/// Nowe miejsca pozycji po zmianie listy. `order` – dawne numery w nowej kolejności, `old_len` –
/// dawna długość; `None` na miejscu usuniętych pozycji.
pub fn moved(order: &[usize], old_len: usize) -> Vec<Option<usize>> {
    let mut map = vec![None; old_len];
    for (new, &old) in order.iter().enumerate() {
        if let Some(m) = map.get_mut(old) {
            *m = Some(new);
        }
    }
    map
}

/// Przenosi numery pozycji listy `list` (kolejka, historia) na nowe miejsca; usunięte znikają.
pub fn remap(entries: &mut Vec<(u64, usize)>, list: u64, map: &[Option<usize>]) {
    entries.retain_mut(|(l, i)| {
        if *l != list {
            return true;
        }
        match map.get(*i).copied().flatten() {
            Some(n) => {
                *i = n;
                true
            }
            None => false,
        }
    });
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub lists: Vec<Playlist>,
    pub active: usize,
}

fn file() -> PathBuf {
    crate::paths::data().join("playlists.json")
}

impl Store {
    pub fn load() -> Store {
        let mut s: Store = crate::paths::load_from(&file());
        if s.lists.is_empty() {
            s.lists.push(Playlist { id: 1, name: "Kolejka".into(), ..Default::default() });
        }
        s.active = s.active.min(s.lists.len() - 1);
        s
    }

    pub fn save(&self) {
        crate::paths::write_sealed(&file(), &serde_json::to_vec(self).unwrap_or_default());
    }

    pub fn next_id(&self) -> u64 {
        self.lists.iter().map(|l| l.id).max().unwrap_or(0) + 1
    }
}

fn resolve(base: &Path, entry: &str) -> String {
    let e = entry.trim();
    if meta::is_url(e) {
        return e.to_string();
    }
    let e = e.strip_prefix("file:///").map(|s| s.replace("%20", " ")).unwrap_or_else(|| e.to_string());
    let p = Path::new(&e);
    if p.is_absolute() {
        e.replace('/', "\\")
    } else {
        base.join(p).to_string_lossy().replace('/', "\\")
    }
}

/// Tekst pliku listy: UTF-8 albo Windows-1250 (stare listy M3U i arkusze CUE).
fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(match std::str::from_utf8(&bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes.iter().map(|&b| cp1250(b)).collect(),
    })
}

/// Utwory z pliku listy, gotowe do dodania. Arkusz CUE daje osobne utwory z jednego pliku.
pub fn import_tracks(path: &Path) -> Vec<TrackInfo> {
    if meta::ext(path) == "cue" {
        return read_text(path).map(|t| cue_tracks(&t, path.parent().unwrap_or(Path::new(".")))).unwrap_or_default();
    }
    import(path)
        .into_iter()
        .map(|(e, title, dur)| {
            let mut t = if meta::is_url(&e) { TrackInfo { path: e, ..Default::default() } } else { meta::read(Path::new(&e)) };
            if t.title.is_empty() {
                t.title = title.unwrap_or_default();
            }
            if t.duration <= 0.0 {
                t.duration = dur;
            }
            t
        })
        .collect()
}

/// Utwór z arkusza CUE przed połączeniem z danymi pliku.
#[derive(Clone, Debug, Default, PartialEq)]
struct CueTrack {
    file: String,
    number: u32,
    title: String,
    artist: String,
    start: f64,
    /// Początek następnego utworu w tym samym pliku; 0 – do końca pliku.
    end: f64,
}

/// Dane całej płyty z arkusza.
#[derive(Clone, Debug, Default, PartialEq)]
struct CueDisc {
    title: String,
    artist: String,
    genre: String,
    year: u32,
}

fn parse_cue(text: &str) -> (CueDisc, Vec<CueTrack>) {
    let mut disc = CueDisc::default();
    let mut out: Vec<CueTrack> = Vec::new();
    let mut file = String::new();
    // Utwór bez INDEX 01 (np. ścieżka danych) nie trafia na listę.
    let mut cur: Option<CueTrack> = None;
    let value = |s: &str| s.trim().trim_matches('"').trim().to_string();
    for l in text.lines() {
        let l = l.trim();
        let (cmd, rest) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
        let rest = rest.trim();
        match cmd.to_ascii_uppercase().as_str() {
            "FILE" => {
                // Po nazwie jest typ: FILE "Album.flac" WAVE.
                file = match rest.strip_prefix('"').and_then(|r| r.split_once('"')) {
                    Some((name, _)) => name.to_string(),
                    None => rest.rsplit_once(' ').map(|(n, _)| n).unwrap_or(rest).trim().to_string(),
                };
            }
            "TRACK" => {
                let audio = rest.to_ascii_uppercase().contains("AUDIO");
                let number = rest.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
                cur = audio.then(|| CueTrack { number, ..Default::default() });
            }
            "TITLE" => match &mut cur {
                Some(t) => t.title = value(rest),
                None if out.is_empty() => disc.title = value(rest),
                None => {}
            },
            "PERFORMER" => match &mut cur {
                Some(t) => t.artist = value(rest),
                None if out.is_empty() => disc.artist = value(rest),
                None => {}
            },
            "REM" => {
                if let Some((k, v)) = rest.split_once(char::is_whitespace) {
                    match k.to_ascii_uppercase().as_str() {
                        "GENRE" => disc.genre = value(v),
                        "DATE" => disc.year = value(v).get(..4).and_then(|y| y.parse().ok()).unwrap_or(0),
                        _ => {}
                    }
                }
            }
            "INDEX" => {
                let mut p = rest.split_whitespace();
                if p.next().and_then(|n| n.parse::<u32>().ok()) != Some(1) {
                    continue;
                }
                let Some(start) = p.next().and_then(cue_time) else { continue };
                if let Some(t) = &cur {
                    let t = CueTrack { file: file.clone(), start, ..t.clone() };
                    if let Some(prev) = out.last_mut().filter(|p| p.file == file && start > p.start) {
                        prev.end = start;
                    }
                    out.push(t);
                }
            }
            _ => {}
        }
    }
    (disc, out)
}

/// „mm:ss:ff” – 75 ramek na sekundę, jak na płycie CD.
fn cue_time(s: &str) -> Option<f64> {
    let p: Vec<f64> = s.split(':').map(|x| x.parse::<u32>().map(f64::from)).collect::<Result<_, _>>().ok()?;
    match p[..] {
        [m, s, f] => Some(m * 60.0 + s + f / 75.0),
        _ => None,
    }
}

fn cue_tracks(text: &str, base: &Path) -> Vec<TrackInfo> {
    let (disc, cues) = parse_cue(text);
    let mut files: std::collections::HashMap<String, TrackInfo> = Default::default();
    let mut out = Vec::new();
    for c in cues {
        let whole = files.entry(c.file.clone()).or_insert_with(|| meta::read(&cue_file(base, &c.file)));
        let mut t = whole.clone();
        t.start = c.start;
        t.end = c.end;
        if t.is_part() {
            t.duration = (if c.end > 0.0 { c.end } else { whole.duration } - c.start).max(0.0);
        }
        let set = |to: &mut String, v: &str| {
            if !v.is_empty() {
                *to = v.to_string();
            }
        };
        set(&mut t.title, &c.title);
        set(&mut t.artist, if c.artist.is_empty() { &disc.artist } else { &c.artist });
        set(&mut t.album, &disc.title);
        set(&mut t.album_artist, &disc.artist);
        set(&mut t.genre, &disc.genre);
        if t.is_part() && c.title.is_empty() {
            t.title = crate::tr!("Track {}", c.number);
        }
        if disc.year > 0 {
            t.year = disc.year;
        }
        t.track = c.number;
        out.push(t);
    }
    out
}

/// Plik dźwiękowy arkusza. Arkusz często wskazuje .wav, który potem spakowano do FLAC lub APE.
fn cue_file(base: &Path, name: &str) -> PathBuf {
    let p = PathBuf::from(resolve(base, name));
    if p.exists() {
        return p;
    }
    ["flac", "ape", "wv", "tta", "m4a", "mp3", "wav"].iter().map(|e| p.with_extension(e)).find(|x| x.exists()).unwrap_or(p)
}

/// Wpisy z pliku listy (ścieżki i adresy) z tytułami, jeśli lista je podaje.
pub fn import(path: &Path) -> Vec<(String, Option<String>, f64)> {
    let Some(text) = read_text(path) else { return Vec::new() };
    let base = path.parent().unwrap_or(Path::new("."));
    let mut out = Vec::new();
    match meta::ext(path).as_str() {
        "pls" => {
            let mut files: Vec<(u32, String)> = Vec::new();
            let mut titles: std::collections::HashMap<u32, String> = Default::default();
            for l in text.lines() {
                let l = l.trim();
                if let Some((k, v)) = l.split_once('=') {
                    let kl = k.to_ascii_lowercase();
                    if let Some(n) = kl.strip_prefix("file").and_then(|n| n.parse().ok()) {
                        files.push((n, resolve(base, v)));
                    } else if let Some(n) = kl.strip_prefix("title").and_then(|n| n.parse().ok()) {
                        titles.insert(n, v.to_string());
                    }
                }
            }
            files.sort_by_key(|f| f.0);
            for (n, f) in files {
                out.push((f, titles.get(&n).cloned(), 0.0));
            }
        }
        "xspf" => {
            for part in text.split("<track>").skip(1) {
                let get = |tag: &str| {
                    let a = part.find(&format!("<{tag}>"))? + tag.len() + 2;
                    let b = part[a..].find(&format!("</{tag}>"))? + a;
                    Some(unescape(&part[a..b]))
                };
                if let Some(loc) = get("location") {
                    let dur = get("duration").and_then(|d| d.parse::<f64>().ok()).map(|d| d / 1000.0).unwrap_or(0.0);
                    out.push((resolve(base, &loc), get("title"), dur));
                }
            }
        }
        _ => {
            let mut title: Option<String> = None;
            let mut dur = 0.0;
            for l in text.lines() {
                let l = l.trim();
                if let Some(info) = l.strip_prefix("#EXTINF:") {
                    if let Some((d, t)) = info.split_once(',') {
                        dur = d.trim().parse().unwrap_or(0.0f64).max(0.0);
                        title = Some(t.trim().to_string());
                    }
                } else if !l.is_empty() && !l.starts_with('#') {
                    out.push((resolve(base, l), title.take(), dur));
                    dur = 0.0;
                }
            }
        }
    }
    out
}

pub fn export_m3u(path: &Path, items: &[TrackInfo]) -> Result<(), String> {
    let mut s = String::from("#EXTM3U\r\n");
    for t in items {
        let who = t.display_artist();
        let name = if who.is_empty() { t.display_title() } else { format!("{who} - {}", t.display_title()) };
        s.push_str(&format!("#EXTINF:{},{}\r\n", t.duration.round() as i64, name));
        // Utwór z arkusza CUE: początek i koniec w zapisie, który rozumie m.in. VLC.
        if t.start > 0.0 {
            s.push_str(&format!("#EXTVLCOPT:start-time={:.3}\r\n", t.start));
        }
        if t.end > 0.0 {
            s.push_str(&format!("#EXTVLCOPT:stop-time={:.3}\r\n", t.end));
        }
        s.push_str(&format!("{}\r\n", t.path));
    }
    std::fs::write(path, s).map_err(|e| e.to_string())
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("%20", " ")
}

fn cp1250(b: u8) -> char {
    const HI: [char; 128] = [
        '€', '?', '‚', '?', '„', '…', '†', '‡', '?', '‰', 'Š', '‹', 'Ś', 'Ť', 'Ž', 'Ź', '?', '‘', '’', '“', '”', '•', '–', '—', '?', '™', 'š',
        '›', 'ś', 'ť', 'ž', 'ź', ' ', 'ˇ', '˘', 'Ł', '¤', 'Ą', '¦', '§', '¨', '©', 'Ş', '«', '¬', '-', '®', 'Ż', '°', '±', '˛', 'ł', '´', 'µ',
        '¶', '·', '¸', 'ą', 'ş', '»', 'Ľ', '˝', 'ľ', 'ż', 'Ŕ', 'Á', 'Â', 'Ă', 'Ä', 'Ĺ', 'Ć', 'Ç', 'Č', 'É', 'Ę', 'Ë', 'Ě', 'Í', 'Î', 'Ď', 'Đ',
        'Ń', 'Ň', 'Ó', 'Ô', 'Ő', 'Ö', '×', 'Ř', 'Ů', 'Ú', 'Ű', 'Ü', 'Ý', 'Ţ', 'ß', 'ŕ', 'á', 'â', 'ă', 'ä', 'ĺ', 'ć', 'ç', 'č', 'é', 'ę', 'ë',
        'ě', 'í', 'î', 'ď', 'đ', 'ń', 'ň', 'ó', 'ô', 'ő', 'ö', '÷', 'ř', 'ů', 'ú', 'ű', 'ü', 'ý', 'ţ', '˙',
    ];
    if b < 128 {
        b as char
    } else {
        HI[(b - 128) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kolejka_idzie_za_utworami() {
        // Lista 1: a b c d e → po usunięciu b i odwróceniu: e d c a.
        let map = moved(&[4, 3, 2, 0], 5);
        assert_eq!(map, vec![Some(3), None, Some(2), Some(1), Some(0)]);
        let mut q = vec![(1, 3), (2, 1), (1, 1), (1, 0)];
        remap(&mut q, 1, &map);
        // Pozycja innej listy zostaje, usunięty utwór znika z kolejki.
        assert_eq!(q, vec![(1, 1), (2, 1), (1, 3)]);
    }

    #[test]
    fn arkusz_cue_dzieli_plik_na_utwory() {
        let text = "REM GENRE Rock\nREM DATE 1991\nPERFORMER \"Zespół\"\nTITLE \"Płyta\"\nFILE \"Album 1.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Raz\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Dwa\"\n    PERFORMER \"Gość\"\n    INDEX 00 03:58:00\n    INDEX 01 04:00:15\nFILE bonus.mp3 MP3\n  TRACK 03 AUDIO\n    INDEX 01 00:00:00\n";
        let (disc, t) = parse_cue(text);
        assert_eq!(disc, CueDisc { title: "Płyta".into(), artist: "Zespół".into(), genre: "Rock".into(), year: 1991 });
        assert_eq!(t.len(), 3);
        assert_eq!((t[0].file.as_str(), t[0].title.as_str(), t[0].start), ("Album 1.wav", "Raz", 0.0));
        assert!((t[0].end - 240.2).abs() < 1e-9);
        assert_eq!((t[1].artist.as_str(), t[1].end), ("Gość", 0.0));
        assert!((t[1].start - 240.2).abs() < 1e-9);
        assert_eq!((t[2].file.as_str(), t[2].start, t[2].end), ("bonus.mp3", 0.0, 0.0));
    }

    #[test]
    fn wyczyszczona_lista_oproznia_kolejke() {
        let mut q = vec![(1, 0), (1, 2)];
        remap(&mut q, 1, &moved(&[], 3));
        assert!(q.is_empty());
    }
}
