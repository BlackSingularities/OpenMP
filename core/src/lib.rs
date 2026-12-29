//! OpenMP – rdzeń: silnik muzyki, warstwa mpv, metadane, biblioteka, playlisty, ustawienia, aktualizacje.

pub mod ai;
pub mod audio;
pub mod coverart;
pub mod dlna;
pub mod i18n;
pub mod instance;
pub mod library;
pub mod listenbrainz;
pub mod lrclib;
pub mod meta;
pub mod mkvsubs;
pub mod mp4subs;
pub mod mpv;
pub mod opensubs;
pub mod paths;
pub mod playlist;
pub mod podcast;
pub mod radio;
pub mod settings;
pub mod tmdb;
pub mod update;
pub mod ytdlp;

/// Wersja programu (CI podaje numer z tagu przy kompilacji).
pub fn version() -> &'static str {
    option_env!("OPENMP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Autor i wsparcie – jedno źródło dla okna „O programie”, stopki ustawień i instalatora.
pub const AUTHOR_LINE: &str = "Adam Rędzikowski · redzikowski.com";
pub const AUTHOR_URL: &str = "https://redzikowski.com";
pub const SUPPORT_URL: &str = "https://buycoffee.to/adamredzikowski";
pub const PAYPAL_URL: &str = "https://paypal.me/AdamRedzikowski";
