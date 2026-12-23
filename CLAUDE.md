# PoE2 Planner: kontekst dla Claude Code

Darmowy planner buildów do Path of Exile 2 na Windows, w Rust (egui/eframe). Interfejs po polsku. Nazwy modów, umiejętności i węzłów zostają po angielsku, jak w grze. Folder projektu: `D:\POE2_Planner`.

## Czego chce użytkownik

- Import postaci i podgląd na bieżąco, jak zmieniają się statystyki wybranej umiejętności.
- Wpływ każdego modyfikatora na obrażenia tej umiejętności.
- Drzewko pasywne i ascendencje prosto z gry.
- Wygląd możliwie jak w oryginale. Obecny wygląd okna jest zaakceptowany.

## Stan: prototyp 0.2

Działa i było sprawdzone na Linuksie: silnik PoB2 bez okna, import i eksport kodu, DPS, wpływ modów, porównanie przedmiotu (sama logika), drzewko z grafikami GGG, dodawanie węzłów, ranking węzłów, zmiana klasy i ascendencji (logika).

Sprawdzone na Windows 11 z PoB2 0.27.0 (22.12.2026): kompilacja, wykrywanie PoB2 z rejestru, Ctrl+V, okno importu, "Kopiuj kod", "Załóż w plannerze", zdejmowanie przedmiotu, zestawy broni, dymki.

Import: lista buildów zapisanych w PoB2, linki i kod. Sprawdzone na prawdziwych buildach z pobb.in, Maxroll i poe.ninja, także z klejnotami.

Najlepsza droga na drzewku: sprawdzona na przykładowej postaci i 3 prawdziwych buildach. Wynik po zastosowaniu zgadza się z zapowiedzią do 1% (różnicę robią węzły atrybutów).

**Nie było sprawdzone:** własna postać użytkownika, pobieranie buildu z pob.codes, poe2db.tw, Pastebin i Rentry, trzeci zestaw broni, przycisk "Wskaż folder PoB2".

## Pierwsze kroki na Windows

1. `cargo build --release`. LuaJIT kompiluje się ze źródeł, więc potrzebne są narzędzia MSVC.
2. Sprawdź, gdzie jest PoB2 i czy `engine::locate` rozpoznaje układ jego folderu.
   Szukanie drogi bez okna: `cargo run -- --route "<folder PoB2>" <punkty> <do przeniesienia> [plik]`. `ROUTE_WIDTH=40` szuka szerzej: wynik nie powinien być wyraźnie lepszy niż zwykły.
   Import z linku bez okna: `cargo run -- --link <adres> [plik]`. Okno na oddzielnych danych: ustaw `LOCALAPPDATA` i `POE2_PLANNER_DOCS` (tylko debug).
   Instalator PoB2 zapisuje folder w rejestrze (`InstallLocation`, w cudzysłowie). U użytkownika to `D:\Path of Building Community (PoE2)`.
3. `cargo run -- --test "<folder PoB2>"`: test silnika bez okna. Tylko wersja debug, bo release nie ma konsoli. Dla przykładowej postaci PoB2 0.27.0 dawało 8171 DPS.
4. `cargo run --release` i ręczny test rzeczy z listy "Nie było sprawdzone".

## Budowa

- `src/engine.rs`: LuaJIT (mlua) z kodem PoB2, dekodowanie kodów buildów.
- `src/host.lua`: zastępuje funkcje okienkowe PoB2 i blokuje mu zapis plików. Tej blokady nie usuwaj: chroni buildy i ustawienia użytkownika w PoB2.
- `src/bridge.lua`: tabela `P`, czyli polecenia dla silnika. Odpowiedzi w JSON.
- `src/route.lua`: najlepsza droga na drzewku. Liczy wpływ węzłów i Notable razem z dojściem, potem trzyma kilka najlepszych dróg dla każdej liczby punktów. Działa porcjami (`route_step`), żeby okno odpowiadało. Nie obejmuje ascendencji ani punktów zestawów broni.
- `src/worker.rs`: wątek silnika. Polecenia użytkownika mają pierwszeństwo, rankingi liczą się w wolnym czasie.
- `src/tree.rs`: dane i grafiki drzewka oraz rysowanie.
- `src/ui.rs`: okno.
- `src/import.rs`: lista buildów PoB2 i linki. Okno co 2 sekundy sprawdza, czy wczytany plik PoB2 się zmienił, i proponuje nową wersję. `Settings.xml` PoB2 zawiera tokeny GGG: czytamy z niego tylko `buildPath`.
- `src/gear.rs`: ekwipunek wokół postaci i dymki. Treść dymka układa PoB2 (`AddItemTooltip`), a ozdobne nagłówki czytamy z folderu `Assets` zainstalowanego PoB2. Sylwetki przedmiotów rysujemy sami.
- `src/sample.rs`: tworzy `assets/sample.txt` (`cargo run -- --make-sample "<folder PoB2>"`).

## Zasady

- GGG nie przyjmuje teraz nowych aplikacji OAuth, więc postać importujemy z buildu zapisanego w PoB2, z linku albo kodem. Identyfikatora `pob`, którym loguje się PoB2, nie używamy: należy do nich.
- Żadnego czytania pamięci ani plików działającej gry i żadnej automatyzacji: grozi to banem.
- Grafik gry nie dodawaj do repozytorium. Program pobiera je z `grindinggear/poe2-skilltree-export`.
- Planner jest darmowy, a dopisek o braku powiązania z GGG zostaje widoczny w stopce.

## Publikacja

- Repozytorium: https://github.com/Atimaniac/poe2-planner (publiczne). Strona: https://atimaniac.github.io/poe2-planner/ z folderu `docs/` na gałęzi `main`.
- Wydanie: zmień wersję w `Cargo.toml` i opis w `docs/wydanie.md`, potem wypchnij tag `vX.Y.Z`. GitHub Actions zbuduje zip i utworzy wydanie.
- Zrzuty na stronę rób bez drzewka i dymków, bo zawierają grafiki gry.
- `.cargo/config.toml` wbudowuje biblioteki C, żeby program działał bez Visual C++ Redistributable.

## Pułapki

- eframe ma wyłączone domyślne funkcje. `clipboard` i `links` muszą zostać na liście w `Cargo.toml`, bo bez nich po cichu nie działa Ctrl+V, "Kopiuj kod" ani linki.
- Terminal Claude Code ustawia `NoDefaultCurrentDirectoryInExePath=1` i wtedy LuaJIT się nie kompiluje ("minilua is not recognized"). Przed `cargo build` usuń tę zmienną z sesji. W zwykłym terminalu problemu nie ma.
- PoB2 zamienia polskie litery w nazwach przedmiotów na "??".

## Dalej

1. Zmiana gemów i supportów z podglądem DPS.
2. Ikony przedmiotów i umiejętności: nie ma ich w eksporcie GGG, trzeba znaleźć dozwolone źródło.
