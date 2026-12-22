//! Import postaci: buildy zapisane w PoB2 (tylko odczyt) i linki do stron z buildami.
use anyhow::{Result, anyhow};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Build { pub path: PathBuf, pub name: String, pub about: String, pub time: SystemTime }

/// Plik PoB2, z którego pochodzi postać, i jego wersja (czas zapisu w ms).
#[derive(Clone, PartialEq, Debug)]
pub struct Source { pub path: PathBuf, pub stamp: u128 }
impl Source {
    pub fn of(path: &Path) -> Option<Source> {
        let stamp = std::fs::metadata(path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
        Some(Source { path: path.into(), stamp })
    }
    pub fn name(&self) -> String { self.path.file_stem().unwrap_or_default().to_string_lossy().into() }
    pub fn text(&self) -> String { format!("{}\n{}", self.stamp, self.path.to_string_lossy()) }
    pub fn parse(s: &str) -> Option<Source> {
        let (a, b) = s.split_once('\n')?;
        Some(Source { stamp: a.trim().parse().ok()?, path: b.trim().into() })
    }
}

#[cfg(windows)]
fn documents() -> Option<PathBuf> {
    // Tylko do testów okna: inny folder Dokumentów, żeby nie ruszać buildów użytkownika.
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("POE2_PLANNER_DOCS") { return Some(d.into()) }
    // Dokumenty mogą leżeć w OneDrive albo na innym dysku, więc pytamy system.
    let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders").ok()?;
    k.get_value::<String, _>("Personal").ok().map(PathBuf::from)
}
#[cfg(not(windows))]
fn documents() -> Option<PathBuf> { None }

/// Folder buildów PoB2: własny z ustawień PoB2 albo domyślny w Dokumentach.
pub fn folder() -> Option<PathBuf> {
    let user = documents().or_else(|| std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| PathBuf::from(h).join("Documents")))?.join("Path of Building (PoE2)");
    // Settings.xml ma też dane logowania do GGG. Bierzemy z niego tylko ten jeden atrybut.
    let own = std::fs::read_to_string(user.join("Settings.xml")).ok().and_then(|s| attr(&s, "buildPath")).map(PathBuf::from).filter(|p| p.is_dir());
    Some(own.unwrap_or_else(|| user.join("Builds")))
}

fn attr(s: &str, key: &str) -> Option<String> {
    let k = format!(" {key}=\"");
    let rest = &s[s.find(&k)? + k.len()..];
    let v = &rest[..rest.find('"')?];
    Some(v.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"))
}

/// Klasa i poziom z nagłówka buildu. None, gdy to nie jest build z PoE 2.
fn about(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(path).ok()?.take(64 << 10).read_to_end(&mut b).ok()?;
    let s = String::from_utf8_lossy(&b);
    if !s.contains("<PathOfBuilding2") { return None }
    let tag = s.find("<Build ").map(|i| &s[i..]).map(|t| &t[..t.find('>').unwrap_or(t.len())]).unwrap_or("");
    let class = attr(tag, "ascendClassName").filter(|a| !a.is_empty() && a != "None").or_else(|| attr(tag, "className")).unwrap_or_default();
    Some([Some(class).filter(|c| !c.is_empty()), attr(tag, "level").map(|l| format!("poziom {l}"))].into_iter().flatten().collect::<Vec<_>>().join(", "))
}

/// Buildy z folderu i podfolderów, od ostatnio zapisanego.
pub fn list(root: &Path) -> Vec<Build> {
    let mut out = vec![];
    let mut dirs = vec![(root.to_path_buf(), 0)];
    while let Some((d, depth)) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let (Ok(t), p) = (e.file_type(), e.path()) else { continue };
            if t.is_dir() { if depth < 6 { dirs.push((p, depth + 1)) } continue }
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) { continue }
            let (Some(about), Ok(time)) = (about(&p), e.metadata().and_then(|m| m.modified())) else { continue };
            let name = p.strip_prefix(root).unwrap_or(&p).with_extension("").to_string_lossy().replace('\\', "/");
            out.push(Build { path: p, name, about, time });
        }
    }
    out.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Treść buildu. PoB2 mógł być w połowie zapisu, więc sprawdzamy zakończenie pliku.
pub fn read(path: &Path) -> Result<String> {
    let s = String::from_utf8_lossy(&std::fs::read(path).map_err(|e| anyhow!("Nie udało się odczytać buildu: {e}"))?).trim_start_matches('\u{feff}').trim().to_string();
    if !s.contains("<PathOfBuilding2") { return Err(anyhow!("Ten plik nie jest buildem z Path of Exile 2.")) }
    if !s.ends_with("</PathOfBuilding2>") { return Err(anyhow!("Plik buildu jest niepełny. Zapisz go w PoB2 jeszcze raz.")) }
    Ok(s)
}

pub fn ago(t: SystemTime) -> String {
    let m = SystemTime::now().duration_since(t).unwrap_or_default().as_secs() / 60;
    match m { 0 => "przed chwilą".into(), 1..60 => format!("{m} min temu"), 60..1440 => format!("{} godz. temu", m / 60), 1440..2880 => "wczoraj".into(), _ => format!("{} dni temu", m / 1440) }
}

/// Strony z buildami, te same co w PoB2: początek linku i adres surowego kodu.
const SITES: [(&str, &str, &str); 10] = [
    ("maxroll.gg/poe2/pob/", "https://maxroll.gg/poe2/api/pob/", ""),
    ("pobb.in/", "https://pobb.in/pob/", ""),
    ("pob.codes/b/", "https://api.pob.codes/", "/raw"),
    ("poe.ninja/poe2/pob/", "https://poe.ninja/poe2/pob/raw/", ""),
    ("poe.ninja/pob/", "https://poe.ninja/poe2/pob/raw/", ""),
    ("poe2.ninja/pob/", "https://poe.ninja/poe2/pob/raw/", ""),
    ("poe2db.tw/pob/", "https://poe2db.tw/pob/", "/raw"),
    ("pastebin.com/", "https://pastebin.com/raw/", ""),
    ("pastebinp.com/", "https://pastebinp.com/raw/", ""),
    ("rentry.co/", "https://rentry.co/paste/", "/raw"),
];
pub fn is_link(s: &str) -> bool {
    let s = s.trim();
    !s.contains(char::is_whitespace) && (s.starts_with("https://") || s.starts_with("http://") || SITES.iter().any(|x| s.starts_with(x.0)))
}
/// Adres surowego kodu dla linku. Tylko znane strony i zawsze przez https.
pub fn raw_url(link: &str) -> Option<String> {
    let s = link.trim();
    let s = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
    let s = s.strip_prefix("www.").unwrap_or(s);
    let s = s.split(['?', '#']).next()?.trim_end_matches('/');
    let (id, base, end) = SITES.iter().find_map(|x| Some((s.strip_prefix(x.0)?, x.1, x.2)))?;
    let ok = !id.is_empty() && id.split('/').all(|p| !p.is_empty()) && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c));
    ok.then(|| format!("{base}{id}{end}"))
}
pub fn download(link: &str) -> Result<String> {
    let url = raw_url(link).ok_or_else(|| anyhow!("Nie znam tej strony. Działają linki z poe.ninja (poe2/pob), pobb.in, Maxroll (poe2/pob), pob.codes, poe2db.tw, Pastebin i Rentry."))?;
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).https_only(true).user_agent("PoE2-Planner/0.1").build().into();
    let mut r = agent.get(&url).call().map_err(|e| match e {
        ureq::Error::StatusCode(400 | 404 | 410) => anyhow!("Pod tym linkiem nie ma buildu. Sprawdź, czy jest cały."),
        ureq::Error::StatusCode(403 | 429) => anyhow!("Strona chwilowo odmawia pobrania. Spróbuj później albo wklej kod buildu."),
        e => anyhow!("Nie udało się pobrać buildu: {e}"),
    })?;
    let s = r.body_mut().with_config().limit(8 << 20).read_to_string().map_err(|e| anyhow!("Nie udało się pobrać buildu: {e}"))?;
    let s = s.trim().to_string();
    // Sprawdzamy od razu, żeby błąd dotyczył linku, a nie silnika.
    if s.starts_with('<') && s.contains("<PathOfBuilding2") { return Ok(s) }
    crate::engine::decode_code(&s).map_err(|e| anyhow!("Link działa, ale nie prowadzi do buildu PoE 2. {e}"))?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links() {
        for (a, b) in [
            ("https://pobb.in/AbC-1_2", "https://pobb.in/pob/AbC-1_2"), (" http://www.pobb.in/AbC/?x=1#y ", "https://pobb.in/pob/AbC"),
            ("https://poe.ninja/poe2/pob/1a2b", "https://poe.ninja/poe2/pob/raw/1a2b"), ("https://poe2.ninja/pob/1a", "https://poe.ninja/poe2/pob/raw/1a"),
            ("https://maxroll.gg/poe2/pob/xy12", "https://maxroll.gg/poe2/api/pob/xy12"), ("https://poe2db.tw/pob/q1", "https://poe2db.tw/pob/q1/raw"),
            ("https://pob.codes/b/zz", "https://api.pob.codes/zz/raw"), ("pastebin.com/abcd", "https://pastebin.com/raw/abcd"), ("https://rentry.co/abcd", "https://rentry.co/paste/abcd/raw"),
        ] { assert!(is_link(a)); assert_eq!(raw_url(a).as_deref(), Some(b)); }
        for a in ["https://example.com/x", "https://pobb.in/", "https://pobb.in.example.com/x", "https://pobb.in/../x", "https://pobb.in/a@b", "https://poe.ninja/poe2/builds"] { assert_eq!(raw_url(a), None, "{a}"); }
        assert!(!is_link("eNrtXVuT2zay_iss") && !is_link("Item Class: Wands\nRarity: Rare"));
    }
    #[test]
    fn builds() {
        let d = std::env::temp_dir().join(format!("poe2-planner-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Liga ąę")).unwrap();
        let xml = "<?xml version=\"1.0\"?>\n<PathOfBuilding2>\n<Build level=\"92\" className=\"Monk\" ascendClassName=\"Invoker\"/>\n</PathOfBuilding2>\n";
        std::fs::write(d.join("Liga ąę/Mnich v1.2.xml"), xml).unwrap();
        std::fs::write(d.join("poe1.xml"), "<PathOfBuilding></PathOfBuilding>").unwrap();
        std::fs::write(d.join("urwany.xml"), &xml[..60]).unwrap();
        let l = list(&d);
        let b = l.iter().find(|b| b.name == "Liga ąę/Mnich v1.2").expect("build w podfolderze");
        assert_eq!((l.len(), b.about.as_str()), (2, "Invoker, poziom 92"));
        assert!(read(&b.path).is_ok() && read(&d.join("urwany.xml")).is_err() && read(&d.join("poe1.xml")).is_err());
        let s = Source::of(&b.path).unwrap();
        assert_eq!(Source::parse(&s.text()), Some(s));
        assert_eq!(attr("<M buildPath=\"D:/A &amp; B/\"/>", "buildPath").as_deref(), Some("D:/A & B/"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
