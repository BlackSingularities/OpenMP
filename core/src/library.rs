//! Biblioteka muzyki: skanowanie folderów (wielowątkowo, z pamięcią podręczną tagów),
//! statystyki odtworzeń, oceny, ulubione i miejsca wznowienia.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use crate::meta::{self, TrackInfo};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stat {
    pub plays: u32,
    pub last: u64,
    pub rating: u8,
    pub added: u64,
    /// Miejsce, w którym przerwano (wideo, audiobooki).
    pub resume: f64,
    /// Film obejrzany do końca (albo oznaczony ręcznie).
    pub watched: bool,
    /// Łączny czas słuchania / oglądania (s) i pierwsze odtworzenie.
    pub listened: f64,
    pub first: u64,
    /// Film: wybrane ścieżki dźwięku i napisów, przesunięcia (s) i proporcje obrazu.
    pub aid: String,
    pub sid: String,
    pub sub_delay: f64,
    pub audio_delay: f64,
    pub aspect: i32,
}

/// Czas odtwarzania jednego dnia (s): muzyka i filmy.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub music: f64,
    pub video: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub map: HashMap<String, Stat>,
    pub recent: Vec<String>,
    /// Dziennik odtworzeń: (czas, klucz pliku) – najnowsze na końcu.
    pub log: Vec<(u64, String)>,
    /// Czas odtwarzania wg dnia (numer dnia od 1970 w czasie lokalnym przybliżonym do UTC).
    pub days: std::collections::BTreeMap<u32, Day>,
}

impl Stats {
    pub fn load() -> Stats {
        crate::paths::load_json("stats.json")
    }
    pub fn save(&self) {
        crate::paths::save_json("stats.json", self);
    }
    pub fn get(&self, p: &str) -> Stat {
        self.map.get(&key(p)).cloned().unwrap_or_default()
    }
    pub fn entry(&mut self, p: &str) -> &mut Stat {
        self.map.entry(key(p)).or_default()
    }
    pub fn played(&mut self, p: &str) {
        let now = now();
        let s = self.entry(p);
        s.plays += 1;
        s.last = now;
        if s.first == 0 {
            s.first = now;
        }
        self.log.push((now, key(p)));
        if self.log.len() > 50_000 {
            let cut = self.log.len() - 50_000;
            self.log.drain(..cut);
        }
    }
    /// Dolicza czas słuchania / oglądania pliku i bieżącego dnia.
    pub fn listen(&mut self, p: &str, secs: f64, video: bool) {
        self.entry(p).listened += secs;
        let d = self.days.entry(day(now())).or_default();
        if video {
            d.video += secs;
        } else {
            d.music += secs;
        }
    }
    /// Pliki przeniesione lub przemianowane między skanami: ten sam rozmiar, data i długość, a stara
    /// ścieżka zniknęła. Ocena, odtworzenia i historia przechodzą na nową ścieżkę. Zwraca pary
    /// (klucz starej ścieżki, nowa ścieżka) – do poprawienia list.
    pub fn follow_moved(&mut self, old: &[TrackInfo], new: &[TrackInfo]) -> HashMap<String, String> {
        let have: HashSet<String> = new.iter().map(|t| key(&t.path)).collect();
        let before: HashSet<String> = old.iter().map(|t| key(&t.path)).collect();
        let mut by: HashMap<(u64, u64), Vec<&TrackInfo>> = HashMap::new();
        for t in new.iter().filter(|t| t.size > 0) {
            by.entry((t.size, t.modified)).or_default().push(t);
        }
        let mut moves: HashMap<String, String> = HashMap::new();
        let mut used: HashSet<String> = HashSet::new();
        for o in old {
            let from = key(&o.path);
            if have.contains(&from) {
                continue;
            }
            // Kopia na inny dysk bywa w bibliotece, zanim zniknie oryginał – liczy się, gdy nie ma jeszcze statystyk.
            let mut found = by.get(&(o.size, o.modified)).into_iter().flatten().filter(|t| {
                let k = key(&t.path);
                (t.duration - o.duration).abs() < 0.5 && !used.contains(&k) && (!before.contains(&k) || !self.map.contains_key(&k))
            });
            // Kilka jednakowych plików – nie wiadomo, który to ten.
            if let (Some(t), None) = (found.next(), found.next()) {
                used.insert(key(&t.path));
                moves.insert(from, t.path.clone());
            }
        }
        if moves.is_empty() {
            return moves;
        }
        for (from, to) in &moves {
            if let Some(s) = self.map.remove(from) {
                self.map.entry(key(to)).or_insert(s);
            }
        }
        for (_, k) in &mut self.log {
            if let Some(to) = moves.get(k) {
                *k = key(to);
            }
        }
        for r in &mut self.recent {
            if let Some(to) = moves.get(&key(r)) {
                *r = to.clone();
            }
        }
        moves
    }
    pub fn touch_recent(&mut self, p: &str) {
        self.recent.retain(|r| !same(r, p));
        self.recent.insert(0, p.to_string());
        self.recent.truncate(30);
    }
}

/// Numer dnia (od 1970) – do statystyk dziennych.
pub fn day(t: u64) -> u32 {
    (t / 86_400) as u32
}

pub fn key(p: &str) -> String {
    p.to_lowercase()
}

/// Ten sam tekst bez względu na wielkość liter – także polskich („Ż” i „ż”).
pub fn same(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// Czy plik leży w folderze `dir` albo w jego podfolderach („D:\Muzyka” nie obejmuje „D:\MuzykaInna”).
pub fn under(path: &str, dir: &str) -> bool {
    rel_to(path, dir).is_some()
}

/// Zostawia tylko pliki leżące w którymś z folderów biblioteki.
pub fn keep_in(tracks: &mut Vec<TrackInfo>, folders: &[String]) {
    tracks.retain(|t| folders.iter().any(|f| under(&t.path, f)));
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub tracks: Vec<TrackInfo>,
    pub videos: Vec<TrackInfo>,
    pub scanned: u64,
}

fn file() -> PathBuf {
    crate::paths::cache().join("library.json")
}

impl Library {
    pub fn load() -> Library {
        crate::paths::load_from(&file())
    }
    pub fn save(&self) {
        crate::paths::write_sealed(&file(), &serde_json::to_vec(self).unwrap_or_default());
    }
}

/// Postęp skanowania.
pub struct Progress {
    pub found: AtomicUsize,
    pub done: AtomicUsize,
    pub cancel: AtomicBool,
    /// Foldery zmieniły się w trakcie – po zakończeniu trzeba przejrzeć je jeszcze raz.
    pub again: AtomicBool,
}

impl Default for Progress {
    fn default() -> Self {
        Progress { found: AtomicUsize::new(0), done: AtomicUsize::new(0), cancel: AtomicBool::new(false), again: AtomicBool::new(false) }
    }
}

/// Foldery pomijane przy przeglądaniu (systemowe, kosz, ukryte).
fn skip_dir(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.starts_with('.') || l == "$recycle.bin" || l == "system volume information" || l == "@eadir" || l == "#recycle" || l == "node_modules"
}

/// Pliki w folderach – także udziały sieciowe (\\serwer\udział) i dyski zmapowane.
/// `kind`: 0 – muzyka, 1 – wideo, 2 – wszystko.
pub fn collect_kind(folders: &[String], kind: u8) -> Vec<PathBuf> {
    walk(folders, kind).0
}

/// Pliki w folderach (każdy raz, także gdy jeden folder leży w drugim) i miejsca, których nie dało
/// się odczytać (np. NAS zniknął w trakcie).
fn walk(folders: &[String], kind: u8) -> (Vec<PathBuf>, Vec<String>) {
    let mut out = Vec::new();
    let mut failed = Vec::new();
    let mut seen = HashSet::new();
    for f in folders {
        let walker = walkdir::WalkDir::new(f)
            .follow_links(true)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !e.file_type().is_dir() || !skip_dir(&e.file_name().to_string_lossy()));
        for e in walker {
            let e = match e {
                Ok(e) => e,
                Err(e) => {
                    failed.push(e.path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| f.clone()));
                    continue;
                }
            };
            let p = e.path();
            if !e.file_type().is_file() {
                continue;
            }
            let ok = match kind {
                0 => meta::is_audio(p),
                1 => meta::is_video(p),
                _ => meta::is_media(p),
            };
            if ok && seen.insert(key(&p.to_string_lossy())) {
                out.push(p.to_path_buf());
            }
        }
    }
    (out, failed)
}

/// Wszystkie pliki multimedialne (`audio_only` – bez wideo).
pub fn collect(folders: &[String], audio_only: bool) -> Vec<PathBuf> {
    collect_kind(folders, if audio_only { 0 } else { 2 })
}

/// Czy folder jest teraz osiągalny (dysk sieciowy może być wyłączony).
pub fn reachable(folder: &str) -> bool {
    std::fs::read_dir(folder).is_ok()
}

/// Pełne skanowanie: niezmienione pliki (rozmiar + data) biorą tagi z poprzedniego stanu.
/// Niedostępne foldery (np. wyłączony NAS) zachowują poprzednie wpisy zamiast znikać z biblioteki.
pub fn scan(folders: &[String], old: &[TrackInfo], prog: &Progress, video: bool) -> Vec<TrackInfo> {
    let (online, mut offline): (Vec<String>, Vec<String>) = folders.iter().cloned().partition(|f| reachable(f));
    let (files, failed) = walk(&online, if video { 1 } else { 0 });
    offline.extend(failed);
    prog.found.store(files.len(), Ordering::Relaxed);
    let cache: HashMap<String, &TrackInfo> = old.iter().map(|t| (key(&t.path), t)).collect();
    // Na dyskach sieciowych czas idzie na opóźnienia, nie na procesor – więcej wątków niż rdzeni.
    let threads = (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) * 2).clamp(4, 16);
    let next = AtomicUsize::new(0);
    let results: Vec<Vec<TrackInfo>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut part = Vec::new();
                    loop {
                        if prog.cancel.load(Ordering::Relaxed) {
                            break;
                        }
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(p) = files.get(i) else { break };
                        let ps = p.to_string_lossy();
                        // Plik był na liście przed chwilą, a teraz się nie otwiera: dawny wpis zostaje.
                        let Ok(md) = std::fs::metadata(p) else {
                            part.extend(cache.get(&key(&ps)).map(|t| (*t).clone()));
                            prog.done.fetch_add(1, Ordering::Relaxed);
                            continue;
                        };
                        let size = md.len();
                        let mt = md
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        match cache.get(&key(&ps)) {
                            Some(t) if t.size == size && t.modified == mt => part.push((*t).clone()),
                            _ => part.push(meta::read(p)),
                        }
                        prog.done.fetch_add(1, Ordering::Relaxed);
                    }
                    part
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    });
    let mut all: Vec<TrackInfo> = results.into_iter().flatten().collect();
    if !offline.is_empty() {
        let mut seen: HashSet<String> = all.iter().map(|t| key(&t.path)).collect();
        all.extend(old.iter().filter(|t| offline.iter().any(|f| under(&t.path, f)) && seen.insert(key(&t.path))).cloned());
    }
    if video {
        all.sort_by_key(|t| t.path.to_lowercase());
    } else {
        all.sort_by(album_order);
    }
    all
}

/// Porządek albumowy: wykonawca albumu, rok, album, płyta, numer, nazwa pliku.
pub fn album_order(a: &TrackInfo, b: &TrackInfo) -> std::cmp::Ordering {
    let aa = if a.album_artist.is_empty() { &a.artist } else { &a.album_artist };
    let ba = if b.album_artist.is_empty() { &b.artist } else { &b.album_artist };
    aa.to_lowercase()
        .cmp(&ba.to_lowercase())
        .then(a.year.cmp(&b.year))
        .then(a.album.to_lowercase().cmp(&b.album.to_lowercase()))
        .then(a.disc.cmp(&b.disc))
        .then(a.track.cmp(&b.track))
        .then(a.path.cmp(&b.path))
}

/// Nazwa grupy utworów bez danego tagu – wewnętrzna; na ekranie `group_label`.
pub const UNKNOWN: &str = "(nieznane)";

/// Nazwa grupy do pokazania, w języku programu.
pub fn group_label(name: &str) -> String {
    if name == UNKNOWN { crate::tr!("(unknown)").to_string() } else { name.to_string() }
}

/// Grupa w widoku biblioteki (wykonawca, album, gatunek, rok, folder).
#[derive(Clone, Debug, Default)]
pub struct Group {
    pub name: String,
    pub sub: String,
    pub count: usize,
    pub duration: f64,
    pub first: String,
}

pub fn group_by(tracks: &[TrackInfo], kind: &str) -> Vec<Group> {
    let mut map: HashMap<String, Group> = HashMap::new();
    for t in tracks {
        let (k, sub) = match kind {
            "artist" => (if t.album_artist.is_empty() { t.artist.clone() } else { t.album_artist.clone() }, String::new()),
            "album" => (t.album.clone(), if t.album_artist.is_empty() { t.artist.clone() } else { t.album_artist.clone() }),
            "genre" => (t.genre.clone(), String::new()),
            "year" => (if t.year > 0 { t.year.to_string() } else { String::new() }, String::new()),
            _ => (Path::new(&t.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), String::new()),
        };
        let k = if k.trim().is_empty() { UNKNOWN.to_string() } else { k };
        let id = format!("{}\u{1}{}", k.to_lowercase(), if kind == "album" { sub.to_lowercase() } else { String::new() });
        let g = map.entry(id).or_insert_with(|| Group { name: k.clone(), sub: sub.clone(), first: t.path.clone(), ..Default::default() });
        g.count += 1;
        g.duration += t.duration;
    }
    let mut v: Vec<Group> = map.into_values().collect();
    if kind == "year" {
        v.sort_by(|a, b| b.name.cmp(&a.name));
    } else {
        v.sort_by_key(|g| g.name.to_lowercase());
    }
    v
}

/// Utwory należące do grupy.
pub fn in_group<'a>(tracks: &'a [TrackInfo], kind: &str, name: &str, sub: &str) -> Vec<&'a TrackInfo> {
    let unknown = name == UNKNOWN;
    let eq = |v: &str| if unknown { v.trim().is_empty() } else { same(v, name) };
    tracks
        .iter()
        .filter(|t| match kind {
            "artist" => eq(if t.album_artist.is_empty() { &t.artist } else { &t.album_artist }),
            "album" => eq(&t.album) && same(if t.album_artist.is_empty() { &t.artist } else { &t.album_artist }, sub),
            "genre" => eq(&t.genre),
            "year" => if unknown { t.year == 0 } else { t.year.to_string() == name },
            _ => Path::new(&t.path).parent().map(|p| same(&p.to_string_lossy(), name)).unwrap_or(false),
        })
        .collect()
}

/// Część ścieżki za folderem `dir` (bez separatora), gdy plik leży w nim albo głębiej.
fn rel_to<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    let dir = dir.trim_end_matches(['\\', '/']);
    // Znak po znaku: mała i wielka litera mogą zajmować różną liczbę bajtów.
    let mut rest = path.chars();
    for d in dir.chars() {
        let p = rest.next()?;
        if p != d && !p.to_lowercase().eq(d.to_lowercase()) {
            return None;
        }
    }
    rest.as_str().strip_prefix(['\\', '/'])
}

/// Wszystkie pliki w folderze i jego podfolderach.
pub fn in_tree<'a>(tracks: &'a [TrackInfo], dir: &str) -> Vec<&'a TrackInfo> {
    tracks.iter().filter(|t| rel_to(&t.path, dir).is_some()).collect()
}

/// Bezpośrednie podfoldery `dir` (z liczbą plików w głąb) i pliki leżące wprost w nim.
pub fn folder_children<'a>(tracks: &'a [TrackInfo], dir: &str) -> (Vec<Group>, Vec<&'a TrackInfo>) {
    let base = dir.trim_end_matches(['\\', '/']);
    let mut map: HashMap<String, Group> = HashMap::new();
    let mut direct = Vec::new();
    for t in tracks {
        let Some(rel) = rel_to(&t.path, base) else { continue };
        match rel.find(['\\', '/']) {
            Some(i) => {
                let child = format!("{base}\\{}", &rel[..i]);
                let g = map.entry(child.to_lowercase()).or_insert_with(|| Group { name: child, first: t.path.clone(), ..Default::default() });
                g.count += 1;
                g.duration += t.duration;
            }
            None => direct.push(t),
        }
    }
    let mut v: Vec<Group> = map.into_values().collect();
    v.sort_by_key(|g| g.name.to_lowercase());
    (v, direct)
}

/// Wyszukiwanie po wszystkich polach; słowa muszą wystąpić wszystkie.
pub fn matches(t: &TrackInfo, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    let hay = format!("{} {} {} {} {} {} {}", t.title, t.artist, t.album, t.album_artist, t.genre, t.year, t.path).to_lowercase();
    words.iter().all(|w| hay.contains(w.as_str()))
}

/// Zapytanie z filtrami – podstawa wyszukiwania i inteligentnych list. Obok zwykłych słów:
/// `ocena>=4`, `rok:1990-1999`, `rok>2000`, `gatunek:rock`, `wykonawca:queen`, `album:…`,
/// `odtworzenia>=10`, `format:flac`, `dodane<30` (dni), `dlugosc>6` (minuty).
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub words: Vec<String>,
    text: Vec<(Field, String)>,
    nums: Vec<(Field, Op, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Rating,
    Year,
    Plays,
    Added,
    Length,
    Genre,
    Artist,
    Album,
    Format,
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

fn field(k: &str) -> Option<Field> {
    Some(match k {
        "ocena" | "rating" => Field::Rating,
        "rok" | "year" => Field::Year,
        "odtworzenia" | "plays" => Field::Plays,
        "dodane" | "added" => Field::Added,
        "dlugosc" | "długość" | "czas" | "length" => Field::Length,
        "gatunek" | "genre" => Field::Genre,
        "wykonawca" | "artist" => Field::Artist,
        "album" => Field::Album,
        "format" | "ext" => Field::Format,
        _ => return None,
    })
}

impl Query {
    pub fn parse(q: &str) -> Query {
        let mut out = Query::default();
        for tok in q.to_lowercase().split_whitespace() {
            if !out.add_filter(tok) {
                out.words.push(tok.to_string());
            }
        }
        out
    }

    fn add_filter(&mut self, tok: &str) -> bool {
        for (sym, op) in [(">=", Op::Ge), ("<=", Op::Le), (">", Op::Gt), ("<", Op::Lt), (":", Op::Eq), ("=", Op::Eq)] {
            let Some((k, v)) = tok.split_once(sym) else { continue };
            let Some(f) = field(k) else { return false };
            if v.is_empty() {
                return false;
            }
            let numeric = matches!(f, Field::Rating | Field::Year | Field::Plays | Field::Added | Field::Length);
            if !numeric {
                self.text.push((f, v.replace('_', " ")));
                return true;
            }
            // Zakres „1990-1999”.
            if let Some((a, b)) = v.split_once('-') {
                if let (Ok(a), Ok(b)) = (a.parse::<f64>(), b.parse::<f64>()) {
                    self.nums.push((f, Op::Ge, a));
                    self.nums.push((f, Op::Le, b));
                    return true;
                }
            }
            return match v.replace(',', ".").parse::<f64>() {
                Ok(n) => {
                    self.nums.push((f, op, n));
                    true
                }
                Err(_) => false,
            };
        }
        false
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.text.is_empty() && self.nums.is_empty()
    }

    pub fn matches(&self, t: &TrackInfo, st: &Stat) -> bool {
        if !matches(t, &self.words) {
            return false;
        }
        for (f, v) in &self.text {
            let hay = match f {
                Field::Genre => t.genre.to_lowercase(),
                Field::Artist => format!("{} {}", t.artist, t.album_artist).to_lowercase(),
                Field::Album => t.album.to_lowercase(),
                _ => meta::ext(Path::new(&t.path)),
            };
            if !hay.contains(v.as_str()) {
                return false;
            }
        }
        for &(f, op, n) in &self.nums {
            let x = match f {
                Field::Rating => st.rating as f64,
                Field::Year => t.year as f64,
                Field::Plays => st.plays as f64,
                Field::Added => now().saturating_sub(t.modified) as f64 / 86400.0,
                _ => t.duration / 60.0,
            };
            let ok = match op {
                Op::Eq => (x - n).abs() < 0.5,
                Op::Lt => x < n,
                Op::Le => x <= n,
                Op::Gt => x > n,
                Op::Ge => x >= n,
            };
            if !ok {
                return false;
            }
        }
        true
    }
}

pub fn words(q: &str) -> Vec<String> {
    q.to_lowercase().split_whitespace().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(p: &str) -> TrackInfo {
        TrackInfo { path: p.into(), duration: 1.0, ..Default::default() }
    }

    #[test]
    fn drzewo_folderow() {
        let v = vec![t(r"D:\Muzyka\a.mp3"), t(r"D:\Muzyka\Rock\b.mp3"), t(r"D:\Muzyka\Rock\Album\c.flac"), t(r"D:\Muzyka\Jazz\d.mp3"), t(r"D:\MuzykaInna\e.mp3")];
        let (groups, direct) = folder_children(&v, r"D:\Muzyka\");
        assert_eq!(direct.len(), 1);
        let names: Vec<(&str, usize)> = groups.iter().map(|g| (g.name.as_str(), g.count)).collect();
        assert_eq!(names, vec![(r"D:\Muzyka\Jazz", 1), (r"D:\Muzyka\Rock", 2)]);
        assert_eq!(in_tree(&v, r"d:\muzyka").len(), 4);
        assert_eq!(in_tree(&v, r"D:\Muzyka\Rock").len(), 2);
    }

    #[test]
    fn polskie_litery_w_grupach() {
        let a = |p: &str, artist: &str, album: &str| TrackInfo { artist: artist.into(), album: album.into(), genre: artist.into(), ..t(p) };
        let v = vec![a(r"D:\1.mp3", "ŻYWIOŁAK", "ŚWIT"), a(r"D:\2.mp3", "Żywiołak", "Świt"), a(r"D:\3.mp3", "Inny", "Świt")];
        for kind in ["artist", "album", "genre"] {
            for g in group_by(&v, kind) {
                // Kafelek pokazuje tyle utworów, ile jest po wejściu do środka.
                assert_eq!(in_group(&v, kind, &g.name, &g.sub).len(), g.count, "{kind}: {}", g.name);
            }
        }
        assert_eq!(group_by(&v, "artist").len(), 2);
    }

    #[test]
    fn przeniesiony_plik_zachowuje_statystyki() {
        let f = |p: &str, size: u64| TrackInfo { size, modified: 7, ..t(p) };
        let old = vec![f(r"D:\Muzyka\a.mp3", 100), f(r"D:\Muzyka\b.mp3", 200), f(r"D:\Muzyka\c.mp3", 300)];
        let new = vec![f(r"D:\Muzyka\Rock\A.mp3", 100), f(r"D:\Muzyka\b.mp3", 200), f(r"D:\x\1.mp3", 300), f(r"D:\x\2.mp3", 300)];
        let mut s = Stats::default();
        s.entry(&old[0].path).rating = 5;
        s.touch_recent(&old[0].path);
        let moves = s.follow_moved(&old, &new);
        // Dwie jednakowe kopie „c” – bez zgadywania.
        assert_eq!(moves.len(), 1);
        assert_eq!(s.get(&new[0].path).rating, 5);
        assert_eq!(s.get(&old[0].path).rating, 0);
        assert_eq!(s.recent, vec![new[0].path.clone()]);
    }

    #[test]
    fn folder_z_polskimi_literami() {
        assert!(under(r"D:\MUZYKA ŁÓDŹ\a.mp3", r"d:\muzyka łódź\"));
        assert!(!under(r"D:\MuzykaInna\a.mp3", r"D:\Muzyka"));
        assert!(!under(r"D:\Muzyka", r"D:\Muzyka"));
    }

    #[test]
    fn usuniecie_folderu_zostawia_podobne() {
        let mut v = vec![t(r"D:\Muzyka\a.mp3"), t(r"D:\Muzyka\Rock\b.mp3"), t(r"D:\MuzykaInna\c.mp3")];
        keep_in(&mut v, &[r"D:\MuzykaInna".into(), r"D:\Muzyka\Rock".into()]);
        let left: Vec<&str> = v.iter().map(|t| t.path.as_str()).collect();
        assert_eq!(left, vec![r"D:\Muzyka\Rock\b.mp3", r"D:\MuzykaInna\c.mp3"]);
    }

    #[test]
    fn niedostepne_foldery_zostaja_raz() {
        // Oba foldery nie istnieją, a jeden leży w drugim – wpisy zostają, ale bez powtórzeń.
        let root = r"Z:\openmp-brak-takiego-folderu";
        let old = vec![t(&format!(r"{root}\a.mp3")), t(&format!(r"{root}\Rock\b.mp3")), t(&format!(r"{root}2\c.mp3"))];
        let got = scan(&[root.into(), format!(r"{root}\Rock")], &old, &Progress::default(), false);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn zagniezdzone_foldery_bez_powtorzen() {
        let dir = std::env::temp_dir().join(format!("openmp-test-{}", std::process::id()));
        let sub = dir.join("Rock");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.mp3"), b"x").unwrap();
        let files = collect_kind(&[dir.to_string_lossy().into_owned(), sub.to_string_lossy().into_owned()], 0);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(files.len(), 1);
    }
}

#[cfg(test)]
mod query_tests {
    use super::*;

    #[test]
    fn filtry() {
        let t = TrackInfo { path: r"D:\a.flac".into(), artist: "Queen".into(), genre: "Rock".into(), year: 1991, duration: 300.0, ..Default::default() };
        let st = Stat { rating: 4, plays: 12, ..Default::default() };
        assert!(Query::parse("ocena>=4 rok:1990-1999 gatunek:rock format:flac").matches(&t, &st));
        assert!(Query::parse("wykonawca:queen odtworzenia>10 dlugosc<6").matches(&t, &st));
        assert!(!Query::parse("rok>2000").matches(&t, &st));
        assert!(Query::parse("queen").matches(&t, &st));
        assert_eq!(Query::parse("ac/dc:live").words, vec!["ac/dc:live".to_string()]);
    }
}
