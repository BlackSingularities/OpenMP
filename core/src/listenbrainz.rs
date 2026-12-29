//! Scrobbling do ListenBrainz: wysłuchany utwór (połowa albo 4 minuty) trafia do profilu
//! użytkownika. Wystarczy token z https://listenbrainz.org/settings/.
//! Odsłuchy bez internetu czekają w listens.json i idą przy następnej okazji.

use std::sync::Mutex;

use serde_json::{json, Value};

use crate::meta::TrackInfo;

const URL: &str = "https://api.listenbrainz.org/1/submit-listens";
const FILE: &str = "listens.json";
/// Najwięcej odsłuchów w jednym zapytaniu i w kolejce.
const BATCH: usize = 50;
const MAX_WAITING: usize = 5000;

/// Kolejkę wysyła jeden wątek naraz – bez podwójnych odsłuchów.
static LOCK: Mutex<()> = Mutex::new(());

/// Czy utwór jest już „wysłuchany” wg zasad ListenBrainz/Last.fm.
pub fn due(pos: f64, duration: f64) -> bool {
    duration >= 30.0 && pos >= (duration / 2.0).min(240.0)
}

/// Zapisuje odsłuch i wysyła go w tle razem z tymi, które czekały na internet.
pub fn submit(token: &str, t: &TrackInfo, listened_at: u64) {
    let artist = t.display_artist();
    let title = t.display_title();
    if token.trim().is_empty() || artist.trim().is_empty() || title.trim().is_empty() {
        return;
    }
    let mut info = json!({ "media_player": "OpenMP", "submission_client": "OpenMP" });
    if t.duration > 0.0 {
        info["duration_ms"] = json!((t.duration * 1000.0) as u64);
    }
    let mut meta = json!({ "artist_name": artist, "track_name": title, "additional_info": info });
    if !t.album.trim().is_empty() {
        meta["release_name"] = json!(t.album);
    }
    run(token, Some(json!({ "listened_at": listened_at, "track_metadata": meta })));
}

/// Wysyła odsłuchy z poprzednich sesji, które nie doszły (przy starcie programu).
pub fn flush(token: &str) {
    if !token.trim().is_empty() {
        run(token, None);
    }
}

fn run(token: &str, listen: Option<Value>) {
    let auth = format!("Token {}", token.trim());
    std::thread::spawn(move || {
        let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut waiting: Vec<Value> = crate::paths::load_json(FILE);
        if let Some(l) = listen {
            waiting.push(l);
            let over = waiting.len().saturating_sub(MAX_WAITING);
            waiting.drain(..over);
            // Najpierw na dysk – zamknięcie programu w trakcie wysyłania nic nie gubi.
            crate::paths::save_json(FILE, &waiting);
        }
        drain(&mut waiting, |kind, part| {
            let body = json!({ "listen_type": kind, "payload": part });
            match ureq::post(URL).set("Authorization", &auth).timeout(std::time::Duration::from_secs(15)).send_json(body) {
                Ok(_) => Sent::Done,
                Err(e) => {
                    crate::paths::log(&format!("ListenBrainz: {e}"));
                    if matches!(e, ureq::Error::Status(400, _)) { Sent::Rejected } else { Sent::Later }
                }
            }
        }, |left| crate::paths::save_json(FILE, &left));
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Sent {
    Done,
    /// Serwer nie przyjmuje danych – ponawianie nic nie da.
    Rejected,
    /// Brak sieci, zły token, przeciążenie – spróbujemy później.
    Later,
}

/// Wysyła kolejkę partiami, od najstarszych. Odrzuconą partię rozbija na pojedyncze odsłuchy,
/// żeby jeden błędny nie zabrał pozostałych.
fn drain(waiting: &mut Vec<Value>, send: impl Fn(&str, &[Value]) -> Sent, save: impl Fn(&[Value])) {
    let mut singles = 0;
    while !waiting.is_empty() {
        let n = if singles > 0 { 1 } else { waiting.len().min(BATCH) };
        match send(if n == 1 { "single" } else { "import" }, &waiting[..n]) {
            Sent::Later => break,
            Sent::Rejected if n > 1 => {
                singles = n;
                continue;
            }
            _ => {}
        }
        singles = singles.saturating_sub(1);
        waiting.drain(..n);
        save(waiting);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kolejka_bez_internetu_zostaje() {
        let mut q = vec![json!(1), json!(2)];
        drain(&mut q, |_, _| Sent::Later, |_| panic!("nic nie wysłano"));
        assert_eq!(q.len(), 2);
    }

    #[test]
    fn bledny_odsluch_nie_zabiera_pozostalych() {
        let mut q: Vec<Value> = (0..60).map(|i| json!(i)).collect();
        let ok = std::cell::RefCell::new(Vec::new());
        let send = |_: &str, part: &[Value]| {
            if part.contains(&json!(7)) {
                return Sent::Rejected;
            }
            ok.borrow_mut().extend(part.to_vec());
            Sent::Done
        };
        drain(&mut q, send, |_| {});
        assert!(q.is_empty());
        assert_eq!(ok.borrow().len(), 59);
    }
}
