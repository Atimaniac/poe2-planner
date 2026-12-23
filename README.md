# PoE2 Planner

Darmowy planner buildów do Path of Exile 2 na Windows. Pokazuje, ile DPS daje każdy modyfikator na Twoich przedmiotach i każdy węzeł drzewka, i od razu przelicza postać po zmianie.

**[Pobierz](https://github.com/Atimaniac/poe2-planner/releases/latest)** · **[Strona projektu](https://atimaniac.github.io/poe2-planner/)** · [Zgłoś błąd](https://github.com/Atimaniac/poe2-planner/issues)

![Ekwipunek w PoE2 Planner: przedmioty wokół postaci, DPS i wpływ modyfikatorów](docs/ekwipunek.jpg)

> **English:** a free Path of Exile 2 build planner for Windows, written in Rust. It runs the Path of Building 2 engine in the background and shows how much DPS each item modifier and passive node is worth. The interface is in Polish; mod, skill and passive names stay in English.

To wersja 0.2, czyli prototyp. Obliczenia pochodzą z silnika Path of Building 2, który musi być zainstalowany na komputerze.

## Co potrafi

- **Wpływ modyfikatorów.** Każdy mod na założonych przedmiotach ma podany udział w DPS wybranej umiejętności. Silnik liczy postać z modem i bez niego.
- **Ekwipunek jak w grze.** Przedmioty wokół postaci, zestawy broni I i II, flaszki, charmy i klejnoty. Po najechaniu widać dymek z kolorami i wymaganiami.
- **Porównanie przedmiotu.** Skopiuj przedmiot w grze (Ctrl+C), wklej w plannerze (Ctrl+V) i zobacz zmianę DPS, życia, Energy Shield i EHP. Jednym kliknięciem założysz go w plannerze.
- **Drzewko pasywne i ascendencje.** Dane i grafiki z oficjalnego eksportu GGG. Najechanie na węzeł pokazuje jego wpływ, także razem z dojściem.
- **Najlepsze węzły w pobliżu.** Ranking notable do 7 punktów od Twojej ścieżki, według zysku DPS na punkt.
- **Najlepsza droga.** Podajesz liczbę punktów, a planner układa drogę, która najbardziej podnosi DPS, i podaje kolejność brania węzłów. Może też przenieść słabe punkty i pilnować życia, Energy Shield i EHP. To najlepsza znaleziona droga, bez gwarancji, że lepszej nie ma.
- **Import i eksport.** Buildy zapisane w PoB2, linki i kody. Zmieniony build skopiujesz z powrotem do PoB2.

## Instalacja

Potrzebujesz Windows 10 lub 11 (64-bit).

1. Zainstaluj [Path of Building 2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/releases) i uruchom go raz.
2. Pobierz `PoE2-Planner-Windows.zip` z [najnowszego wydania](https://github.com/Atimaniac/poe2-planner/releases/latest) i rozpakuj.
3. Uruchom `PoE2 Planner.exe`. Za pierwszym razem pobierze drzewko i grafiki z eksportu GGG (około 13 MB).

Planner sam szuka PoB2. Jeśli go nie znajdzie, wskaż folder, w którym leży `Launch.lua`.

Program nie jest podpisany cyfrowo, więc Windows może pokazać ostrzeżenie SmartScreen. Pliki wydań buduje GitHub Actions z tego repozytorium, a obok jest suma SHA-256. Możesz też [zbudować program samodzielnie](#budowanie-ze-źródeł).

## Import postaci

1. W PoB2 otwórz Import/Export Build, zaloguj się, pobierz postać i zapisz build (Ctrl+S).
2. W plannerze kliknij „Importuj postać” i wybierz build z listy. Gdy zapiszesz go w PoB2 ponownie, planner zaproponuje nową wersję.

Możesz też wkleić kod buildu albo link z poe.ninja (`poe2/pob`), pobb.in, Maxroll (`poe2/pob`), pob.codes, poe2db.tw, Pastebin lub Rentry.

Logowania kontem Path of Exile w samym plannerze nie ma, bo GGG nie przyjmuje obecnie nowych aplikacji.

## Bezpieczeństwo i prywatność

- Planner nie czyta pamięci ani plików gry i niczego w niej nie automatyzuje.
- Pliki PoB2 tylko czyta. Nie zmieni Twoich buildów ani ustawień.
- Nie zbiera danych. Łączy się z GitHubem po dane drzewka i ze stroną, z której importujesz link.
- Swoje dane trzyma w `%LOCALAPPDATA%\PoE2 Planner`. Aby pobrać drzewko od nowa po patchu, usuń tam folder `game`.

## Czego jeszcze nie ma

- Zmiany gemów i supportów z podglądem DPS.
- Obrazków przedmiotów i umiejętności. Nie ma ich w eksporcie GGG, więc planner rysuje sylwetki.
- Angielskiej wersji interfejsu.

## Budowanie ze źródeł

Potrzebny jest [Rust](https://rustup.rs) i Visual Studio Build Tools z obsługą C++ (LuaJIT kompiluje się ze źródeł).

```powershell
cargo build --release
```

Testy i sprawdzenie silnika bez okna (tylko wersja debug):

```powershell
cargo test
```

```powershell
cargo run -- --test "<folder PoB2>"
```

| Plik | Za co odpowiada |
|---|---|
| `src/engine.rs`, `src/bridge.lua`, `src/host.lua` | PoB2 uruchomiony bez okna, tylko do odczytu |
| `src/worker.rs` | obliczenia w osobnym wątku |
| `src/route.lua` | szukanie najlepszej drogi na drzewku |
| `src/tree.rs` | drzewko i grafiki z eksportu GGG |
| `src/gear.rs` | ekwipunek i dymki przedmiotów |
| `src/import.rs` | buildy z PoB2 i linki |
| `src/ui.rs` | okno |

## Licencje i podziękowania

Obliczenia wykonuje [Path of Building 2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2) (MIT, `assets/PoB-LICENSE.md`). Dane drzewka pochodzą z [poe2-skilltree-export](https://github.com/grindinggear/poe2-skilltree-export). Czcionka Cinzel: OFL (`assets/Cinzel-OFL.txt`). Pliki gry nie są częścią tego repozytorium.

This product isn't affiliated with or endorsed by Grinding Gear Games in any way.
