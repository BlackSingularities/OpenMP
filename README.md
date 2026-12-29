<!-- header:start -->
<h1 align="center">OpenMP</h1>

<p align="center">
  <a href="https://redzikowski.com/portfolio/openmp"><img src="docs/readme/icon.png" alt="OpenMP" width="128" height="128"></a>
</p>

<p align="center">
  <strong>Odtwarzacz muzyki i wideo dla Windows – duża okładka z wizualizacją, akcent z okładki w całym interfejsie, własny silnik dźwięku, biblioteka także z dysków sieciowych i minimalistyczny tryb wideo.</strong><br>
  <em>A music and video player for Windows – a large cover with visualisation, an accent colour taken from the cover across the interface, its own audio engine, a library that includes network drives and a minimalist video mode.</em>
</p>

<p align="center">
  <a href="https://redzikowski.com/portfolio/openmp"><img alt="download" src="https://img.shields.io/github/v/release/BlackSingularities/OpenMP?label=download&color=fe7d37&filter=v*"></a>
  <a href="https://buycoffee.to/adamredzikowski"><img alt="support buycoffee.to" src="https://img.shields.io/badge/support-buycoffee.to-ff5f5f"></a>
  <a href="https://paypal.me/AdamRedzikowski"><img alt="support PayPal" src="https://img.shields.io/badge/support-PayPal-0070ba"></a>
  <img alt="Windows 10+" src="https://img.shields.io/badge/Windows-10%2B-0078D4">
</p>

<p align="center">
  <img src="docs/readme/screenshot-1.webp" alt="Radio internetowe: katalog stacji z kraju i świata" width="860">
</p>
<!-- header:end -->

Odtwarzacz muzyki i wideo dla Windows 10 i 11. Natywny program w Rust ze Slint: szybki start, jeden lekki plik i własny silnik dźwięku.

## Muzyka

- **Teraz odtwarzane** – duża okładka z poświatą, szeryfowy tytuł, wykonawca i album, etykiety formatu (format, częstotliwość, bitrate, kanały). Akcent całego interfejsu płynie z okładki bieżącego utworu.
- **Wizualizacja na okładce** – słupki ze szczytami, widmo, oscyloskop albo wskaźniki VU liczone wprost z próbek, nałożone na dolną część okładki (przełącznik na okładce, można też wyłączyć). Widoczna w każdym widoku.
- **Taśma utworu** – pasek przewijania z falą całego utworu w czterech stylach (fala, słupki, od dołu, kontur), z podglądem czasu pod kursorem i znacznikami pętli A-B. Ten sam pasek jest w każdym widoku.
- **Silnik dźwięku** – przejścia bez przerw, płynne przenikanie, korektor 18-pasmowy z presetami, własnymi ustawieniami i dopasowaniem do gatunku utworu, ReplayGain (utwór lub album) z ogranicznikiem, szybkość i wysokość dźwięku, wybór urządzenia wyjściowego, łagodna pauza.
- **Teksty** – pliki `.lrc` obok utworu, teksty z tagów i [LRCLIB](https://lrclib.net) dla brakujących (do serwera trafiają tylko wykonawca, tytuł, album i czas trwania). Wersje z sygnaturami czasu przewijają się razem z utworem, a pobrany tekst można zapisać obok pliku.
- **Listy** – wiele kart z listami, grupowanie według albumów, kolejka, historia, losowanie i powtarzanie, „zatrzymaj po bieżącym”, wyszukiwanie, przeciąganie plików i folderów, import M3U/M3U8, PLS i CUE (arkusz CUE dzieli plik z całą płytą na osobne utwory), eksport do M3U.
- **Edytor tagów** – także dla wielu plików naraz, z okładką.
- **Radio internetowe** – wyszukiwarka stacji, ulubione stacje i tytuły z nadawanego strumienia.

## Wideo

- Wideo jest częścią programu: wyjście do biblioteki nie przerywa filmu – gra dalej w miejscu okładki, w obrazie w obrazie albo jako sam dźwięk.
- Dwa widoki filmu: kinowy (obraz na całe okno, sterowanie samo się chowa) i szeroki (scena z panelem listy, ścieżek, napisów, obrazu i szczegółów). Na pełnym ekranie zawsze autoukrywanie.
- Poświata z obrazu (Ambilight) wokół filmu i w czarnych pasach, kolor przewodni programu podąża za barwami filmu, podgląd klatek nad paskiem przewijania.
- Cztery poziomy jakości skalowania, wybór dekodowania sprzętowego, płynny ruch (interpolacja), usuwanie pasm, mapowanie tonów HDR; powiększenie, przesuwanie, obrót i proporcje obrazu.
- Napisy (ASS, SRT, PGS) z własnym stylem, ścieżki dźwiękowe, tryb nocny i wzmocnienie do 200%, rozdziały na pasku, wznawianie od miejsca przerwania, zrzuty klatek, usuwanie przeplotu, dopasowanie okna do filmu.
- Silnik wideo to libmpv, więc obsługiwany jest praktycznie każdy format.
- Linki do serwisów wideo otwiera [yt-dlp](https://github.com/yt-dlp/yt-dlp). Gdy nie ma go w systemie, a link się nie otworzy, program pobiera go z oficjalnych wydań i sprawdza sumę SHA-256; można to wyłączyć w ustawieniach.

## Biblioteka

- Osobne biblioteki muzyki i wideo z własnymi listami folderów.
- Dyski sieciowe: ścieżki UNC (`\serwer\udział`) i dyski zmapowane. Niedostępny serwer NAS nie usuwa wpisów z biblioteki.
- Muzyka: wykonawcy, albumy (z okładkami), gatunki, lata, foldery, ulubione, najczęściej odtwarzane, ostatnio dodane i historia, ze statystykami odtworzeń.
- Wideo: wszystkie filmy, foldery, „Kontynuuj oglądanie” i ostatnio dodane.

## Widoki

- **Duży**: panel nawigacji z folderami biblioteki, okładka z opisem nad listą lub biblioteką, panel boczny (tekst, informacje, kolejka) i dolny pasek z taśmą utworu, przyciskami odtwarzania, wyjściem dźwięku i głośnością.
- **Pomniejszony** (Ctrl+K): okładka z wizualizacją i tytuł po lewej, ten sam dolny pasek.
- **Miniodtwarzacz** (Ctrl+M): okno na wierzchu z tytułem i paskiem postępu, na którym są przyciski odtwarzania; okładka z wizualizacją pojawia się nad paskiem po najechaniu.

## Windows

Klawisze multimedialne i systemowa nakładka odtwarzania, skojarzenia plików i „Dodaj do listy OpenMP” w menu kontekstowym, jedna instancja, wyłącznik czasowy, blokada usypiania podczas filmu. Program sam pobiera i instaluje kolejne wersje z redzikowski.com – tylko gdy suma SHA-256 instalatora zgadza się z wydaniem na GitHubie.

## Instalacja

Pobierz `OpenMP-Setup-x.y.z.exe` ze strony [redzikowski.com](https://redzikowski.com) i uruchom go. Instalacja obejmuje wszystkich użytkowników komputera i wymaga uprawnień administratora.

## Budowanie

```
cargo build --release -p openmp
```

Do odtwarzania wideo obok `OpenMP.exe` musi leżeć `libmpv-2.dll` (np. z [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases), paczka `mpv-dev-x86_64`). Każda wypchnięta zmiana uruchamia testy rdzenia i sprawdzenie kompilacji. Wydanie powstaje wyłącznie po wypchnięciu tagu `vX.Y.Z`: CI buduje program, instalator (Inno Setup), liczy sumy SHA-256 i publikuje wydanie z numerem wersji z tagu.

## Języki

Interfejs jest po angielsku (język źródłowy) i po polsku; domyślnie program wybiera język Windows, a w Ustawieniach → Wygląd można go zmienić. Teksty w plikach Slint są oznaczone `@tr("…")`, a w kodzie Rust `tr!`, `trn!` (liczba mnoga) i `trc!` (kontekst). Wszystkie tłumaczenia jednego języka leżą w jednym pliku `lang/<kod>/LC_MESSAGES/openmp.po`.

Nowy język:

1. Skopiuj `lang/openmp.pot` do `lang/<kod>/LC_MESSAGES/openmp.po` (np. `lang/de/LC_MESSAGES/openmp.po`).
2. W nagłówku wpisz `Language`, `X-Language-Name` (nazwa języka w nim samym, widoczna w ustawieniach) i `Plural-Forms`.
3. Uzupełnij `msgstr` (np. w Poedit). Znaczniki `{}` i `{n}` muszą zostać.

Program wbudowuje pliki `.po` przy kompilacji – nie trzeba zmieniać kodu. Jeśli język odmienia liczebniki inaczej niż angielski, dopisz jego regułę w `plural_rule` w `core/src/i18n.rs`.

## Licencja

Kod OpenMP: MIT. Instalator zawiera też [libmpv](https://mpv.io) z FFmpeg w kompilacji na licencji GPL-3.0, więc cały pakiet rozpowszechniany jest na jej warunkach. Lista składników, licencji i źródeł: [THIRD-PARTY.md](THIRD-PARTY.md). Interfejs powstał w [Slint](https://slint.dev).

---

**Pomysł i wykonanie: Adam Rędzikowski · [redzikowski.com](https://redzikowski.com)**

<a href="https://buycoffee.to/adamredzikowski" target="_blank"><img src="https://buycoffee.to/static/img/share/share-button-dark--pl.png" style="width: 351px; height: 92px" width="351" height="92" alt="Postaw kawę dla adamredzikowski na buycoffee.to"></a>
<a href="https://paypal.me/AdamRedzikowski" target="_blank"><img src="https://img.shields.io/badge/PayPal-Wesprzyj%20przez%20PayPal-0070ba?style=for-the-badge&logo=paypal&logoColor=white" height="46" alt="Wesprzyj przez PayPal"></a>

## Plakaty

<!-- posters:start -->
<p align="center">
  <img src="docs/posters/windows.png" alt="OpenMP – Windows" width="460">
</p>

<p align="center"><a href="https://redzikowski.com/portfolio/openmp">redzikowski.com/portfolio/openmp</a></p>
<!-- posters:end -->
