use crate::gear::{self, Look};
use crate::import::{self, Build, Source};
use crate::tree::{self, Art, Kind, RawAtlas, Scene, Tree, View};
use crate::worker::{self, Compare, Event, ItemMods, Job, Near, NodeImpact, Plan, Route, Snapshot, Wish};
use eframe::egui::{self, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, RichText, Stroke, Ui, vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

pub const GOLD: Color32 = Color32::from_rgb(216, 177, 104);
pub const TITLE: Color32 = Color32::from_rgb(236, 214, 166);
const TEXT: Color32 = Color32::from_rgb(239, 230, 214);
pub const MUTED: Color32 = Color32::from_rgb(181, 169, 148);
const UP: Color32 = Color32::from_rgb(140, 200, 255);
const DOWN: Color32 = Color32::from_rgb(255, 146, 118);
const BG: Color32 = Color32::from_rgb(18, 16, 14);
const CARD: Color32 = Color32::from_rgb(29, 25, 22);
pub const LINE: Color32 = Color32::from_rgb(58, 49, 40);
const SAMPLE: &str = include_str!("../assets/sample.txt");

enum Load { Progress(usize, usize), Tree(Box<Tree>), Atlas(RawAtlas), Failed(String), Link(u64, Result<String, String>) }
#[derive(PartialEq, Clone, Copy)]
enum Tab { Gear, Tree }

pub struct App {
    jobs: Sender<Job>, events: Receiver<Event>, loads: Receiver<Load>, load_tx: Sender<Load>,
    dir: PathBuf, tab: Tab, tree: Option<Tree>, art: Art, asked: HashSet<String>, view: View,
    progress: Option<(usize, usize)>, load_error: Option<String>,
    engine: Engine, snap: Option<Snapshot>, base: Option<Snapshot>, alloc: HashSet<usize>, busy: bool,
    impact: HashMap<i64, NodeImpact>, wanted: Option<i64>, near: Vec<Near>, near_left: i64, near_fresh: bool, mods: HashMap<String, ItemMods>, slot: Option<String>,
    paste: String, compare: Option<Compare>, compare_raw: String, import: Option<String>, message: Option<(String, bool)>, query: String, original: String, pending: String, restore: Option<String>, look: Look,
    wish: Wish, routing: Option<Route>, plan: Option<Plan>, plan_in: HashSet<usize>, plan_out: HashSet<usize>, route_error: Option<String>,
    builds: Vec<Build>, folder: Option<PathBuf>, source: Option<Source>, pending_source: Option<Source>, fresher: Option<Source>, checked: f64, fetch: u64, fetching: bool,
}
#[derive(PartialEq)]
enum Engine { Missing(String), Starting, Ready }

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_else(|| ".".into());
    base.join("PoE2 Planner")
}
/// Foldery PoB2 zapisane w rejestrze przez jego instalator. Użytkownik mógł wybrać dowolny dysk.
#[cfg(windows)]
fn registry_pob() -> Vec<PathBuf> {
    use winreg::{RegKey, enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE}};
    let mut out = vec![];
    let path = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    for (hive, path) in [(HKEY_CURRENT_USER, path), (HKEY_LOCAL_MACHINE, path), (HKEY_LOCAL_MACHINE, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall")] {
        let Ok(root) = RegKey::predef(hive).open_subkey(path) else { continue };
        for name in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey(name) else { continue };
            if !k.get_value::<String, _>("DisplayName").is_ok_and(|n| n.contains("Path of Building")) { continue }
            // Instalator PoB2 zapisuje ścieżkę w cudzysłowie.
            if let Ok(p) = k.get_value::<String, _>("InstallLocation") { out.push(PathBuf::from(p.trim().trim_matches('"'))) }
        }
    }
    // PoB z pierwszej części gry ma ten sam układ plików, więc PoB2 sprawdzamy najpierw.
    out.sort_by_key(|p| !p.to_string_lossy().contains("PoE2"));
    out
}
#[cfg(not(windows))]
fn registry_pob() -> Vec<PathBuf> { vec![] }
fn find_pob(dir: &Path) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = std::fs::read_to_string(dir.join("pob.txt")).ok().map(|s| PathBuf::from(s.trim())).into_iter().collect();
    c.extend(registry_pob());
    for (v, subs) in [("APPDATA", ["Path of Building Community (PoE2)", "Path of Building (PoE2)"]), ("LOCALAPPDATA", ["Path of Building Community (PoE2)", "Programs/Path of Building Community (PoE2)"]), ("ProgramFiles", ["Path of Building Community (PoE2)", "Path of Building (PoE2)"]), ("ProgramData", ["Path of Building Community (PoE2)", "Path of Building (PoE2)"])] {
        if let Some(b) = std::env::var_os(v) { for s in subs { c.push(PathBuf::from(&b).join(s)) } }
    }
    if let Some(p) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("pob2"))) { c.push(p) }
    c.into_iter().find(|p| crate::engine::locate(p).is_some())
}

/// Pobiera brakujące pliki z oficjalnego eksportu GGG, potem wczytuje drzewko i grafiki.
fn load_game(dir: PathBuf, fresh: bool, tx: Sender<Load>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let game = dir.join("game");
        let send = |l| { let _ = tx.send(l); ctx.request_repaint(); };
        let work = || -> anyhow::Result<()> {
            std::fs::create_dir_all(game.join("assets"))?;
            let files = tree::files();
            let missing: Vec<_> = files.iter().filter(|f| fresh || !game.join(f).is_file()).collect();
            for (i, f) in missing.iter().enumerate() {
                send(Load::Progress(i, missing.len()));
                let bytes = ureq::get(format!("{}{f}", tree::REPO)).call()?.body_mut().with_config().limit(64 << 20).read_to_vec()?;
                let part = game.join(format!("{f}.part"));
                std::fs::write(&part, bytes)?;
                std::fs::rename(part, game.join(f))?;
            }
            send(Load::Tree(Box::new(Tree::load(&game)?)));
            for a in tree::base_atlases() { send(Load::Atlas(tree::read_atlas(&game, a)?)) }
            Ok(())
        };
        if let Err(e) = work() { send(Load::Failed(format!("{e:#}"))) }
    });
}

pub fn title(size: f32) -> FontId { FontId::new(size, FontFamily::Name("tytul".into())) }
fn number(v: f64) -> String {
    let s = format!("{:.0}", v.abs());
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push('\u{a0}') } o.push(c) }
    if v < -0.5 { format!("−{o}") } else { o }
}
fn dec(v: f64, n: usize) -> String { format!("{v:.n$}").replace('.', ",") }
fn change(new: f64, old: f64) -> f64 { if old.abs() < 1e-9 { if new.abs() < 1e-9 { 0.0 } else { 1.0 } } else { new / old - 1.0 } }
pub fn pct(r: f64) -> String { if r.abs() < 0.0005 { "bez zmian".into() } else { format!("{}{}%", if r > 0.0 { "+" } else { "−" }, dec(r.abs() * 100.0, 1)) } }
pub fn tone(r: f64) -> Color32 { if r.abs() < 0.0005 { MUTED } else if r > 0.0 { UP } else { DOWN } }
pub fn rarity(r: &str) -> Color32 { match r { "UNIQUE" | "RELIC" => Color32::from_rgb(214, 128, 66), "RARE" => Color32::from_rgb(240, 224, 120), "MAGIC" => Color32::from_rgb(150, 150, 255), _ => TEXT } }
pub fn slot_name(s: &str) -> String {
    let t = [("Weapon 1", "Broń"), ("Weapon 2", "Druga ręka"), ("Helmet", "Hełm"), ("Body Armour", "Zbroja"), ("Gloves", "Rękawice"), ("Boots", "Buty"), ("Amulet", "Amulet"), ("Ring", "Pierścień"), ("Belt", "Pas"), ("Flask", "Flaszka"), ("Charm", "Charm"), ("Jewel", "Klejnot")];
    for (a, b) in t { if let Some(r) = s.strip_prefix(a) { return if a == "Jewel" { b.into() } else { format!("{b}{}", r.replace("Swap", "(zestaw 2)")) } } }
    s.into()
}
fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().fill(CARD).stroke(Stroke::new(1.0, LINE)).corner_radius(6).inner_margin(Margin::same(12)).show(ui, |ui| { ui.set_width(ui.available_width()); f(ui) }).inner
}
fn row(ui: &mut Ui, l: impl Into<egui::WidgetText>, r: impl Into<egui::WidgetText>) {
    ui.scope(|ui| { ui.spacing_mut().interact_size.y = 18.0; ui.horizontal(|ui| { ui.label(l); ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(r)); }) });
}
fn head(ui: &mut Ui, s: &str) { ui.label(RichText::new(s).font(title(16.0)).color(TITLE)); }
fn note(ui: &mut Ui, s: impl Into<String>) { ui.label(RichText::new(s).size(12.5).color(MUTED)); }
fn main_button(s: &str) -> egui::Button<'_> { egui::Button::new(RichText::new(s).color(Color32::from_rgb(28, 20, 8)).strong()).fill(GOLD).min_size(vec2(0.0, 34.0)) }
/// Wiersz do kliknięcia: tekst z lewej, liczba z prawej.
fn pick(ui: &mut Ui, on: bool, l: &str, lc: Color32, r: &str, rc: Color32, sub: Option<&str>) -> egui::Response {
    let h = if sub.is_some() { 50.0 } else { 34.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, l));
    let fill = if on { Color32::from_rgb(53, 42, 26) } else if resp.hovered() { Color32::from_rgb(42, 36, 30) } else { CARD };
    ui.painter().rect(rect, 5.0, fill, Stroke::new(1.0, if on || resp.has_focus() { GOLD } else { LINE }), egui::StrokeKind::Inside);
    let y = if sub.is_some() { rect.top() + 16.0 } else { rect.center().y };
    let right = ui.painter().text(egui::pos2(rect.right() - 10.0, y), egui::Align2::RIGHT_CENTER, r, FontId::proportional(14.0), rc);
    let mut j = egui::text::LayoutJob::simple_singleline(l.into(), FontId::proportional(14.0), lc);
    j.wrap = egui::text::TextWrapping::truncate_at_width((right.left() - rect.left() - 22.0).max(20.0));
    let g = ui.painter().layout_job(j);
    ui.painter().galley(egui::pos2(rect.left() + 10.0, y - g.size().y / 2.0), g, lc);
    if let Some(s) = sub { ui.painter().text(egui::pos2(rect.left() + 10.0, rect.bottom() - 14.0), egui::Align2::LEFT_CENTER, s, FontId::proportional(12.5), MUTED); }
    resp
}

/// Pasek tytułu w kolorze okna. Bez tego przy jasnym motywie Windows jest biały z białym napisem.
#[cfg(windows)]
fn dark_title_bar(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    let Ok(RawWindowHandle::Win32(w)) = cc.window_handle().map(|h| h.as_raw()) else { return };
    let bgr = |c: Color32| u32::from_le_bytes([c.r(), c.g(), c.b(), 0]);
    for (key, v) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, 1), (DWMWA_CAPTION_COLOR, bgr(BG)), (DWMWA_TEXT_COLOR, bgr(TITLE))] {
        // Starszy Windows odrzuca nieznane atrybuty, co niczego nie psuje.
        unsafe { DwmSetWindowAttribute(w.hwnd.get() as _, key as u32, (&raw const v).cast(), 4); }
    }
}
#[cfg(not(windows))]
fn dark_title_bar(_: &eframe::CreationContext<'_>) {}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        dark_title_bar(cc);
        let ctx = &cc.egui_ctx;
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("cinzel".into(), std::sync::Arc::new(egui::FontData::from_static(include_bytes!("../assets/Cinzel.ttf"))));
        let mut fam = vec!["cinzel".to_string()];
        fam.extend(fonts.families[&FontFamily::Proportional].clone());
        fonts.families.insert(FontFamily::Name("tytul".into()), fam);
        ctx.set_fonts(fonts);
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|s| {
            let v = &mut s.visuals;
            v.override_text_color = Some(TEXT);
            v.panel_fill = BG; v.window_fill = CARD; v.extreme_bg_color = Color32::from_rgb(11, 9, 8);
            v.window_stroke = Stroke::new(1.0, Color32::from_rgb(102, 85, 63));
            v.selection.bg_fill = Color32::from_rgb(110, 84, 40); v.selection.stroke = Stroke::new(1.0, TITLE);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
            for (w, c, b) in [(&mut v.widgets.inactive, CARD, Color32::from_rgb(102, 85, 63)), (&mut v.widgets.hovered, Color32::from_rgb(48, 40, 31), GOLD), (&mut v.widgets.active, Color32::from_rgb(64, 50, 30), GOLD), (&mut v.widgets.open, Color32::from_rgb(48, 40, 31), GOLD)] {
                w.bg_fill = c; w.weak_bg_fill = c; w.bg_stroke = Stroke::new(1.0, b); w.corner_radius = CornerRadius::same(5); w.expansion = 0.0;
            }
            s.spacing.item_spacing = vec2(8.0, 7.0);
            s.spacing.button_padding = vec2(12.0, 6.0);
            s.spacing.interact_size.y = 30.0;
            for (_, f) in s.text_styles.iter_mut() { f.size = f.size.max(14.0) }
        });
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let (jobs, events) = worker::spawn(ctx.clone());
        let (load_tx, loads) = channel();
        load_game(dir.clone(), false, load_tx.clone(), ctx.clone());
        let mut look = Look::default();
        let engine = match find_pob(&dir) {
            Some(p) => { look.dir(&p); let _ = jobs.send(Job::Start(p)); Engine::Starting }
            None => Engine::Missing(String::new()),
        };
        App {
            jobs, events, loads, load_tx, dir, tab: Tab::Tree, tree: None, art: Art::default(), asked: HashSet::new(), view: View::default(), progress: None, load_error: None,
            engine, snap: None, base: None, alloc: HashSet::new(), busy: true, impact: HashMap::new(), wanted: None, near: vec![], near_left: 0, near_fresh: false, mods: HashMap::new(), slot: None,
            paste: String::new(), compare: None, compare_raw: String::new(), import: None, message: None, query: String::new(), original: String::new(), pending: String::new(), restore: None, look,
            wish: Wish { points: 10, refund: 0, keystones: false, keep: true }, routing: None, plan: None, plan_in: HashSet::new(), plan_out: HashSet::new(), route_error: None,
            builds: vec![], folder: None, source: None, pending_source: None, fresher: None, checked: 0.0, fetch: 0, fetching: false,
        }
    }
    fn send(&mut self, j: Job) {
        if !matches!(j, Job::Node(_) | Job::Export | Job::Route(_) | Job::RouteStop) { self.busy = true; self.message = None; }
        let _ = self.jobs.send(j);
    }
    fn load(&mut self, code: String) { self.load_from(code, None) }
    fn load_from(&mut self, code: String, source: Option<Source>) { self.pending = code.clone(); self.pending_source = source; self.send(Job::Load(code)) }
    fn load_file(&mut self, path: &Path) {
        // Czas pliku bierzemy przed czytaniem: zapis w trakcie da wtedy kolejne powiadomienie, a nie zgubioną zmianę.
        let source = Source::of(path);
        match import::read(path) { Ok(x) => self.load_from(x, source), Err(e) => self.message = Some((format!("{e:#}"), false)) }
    }
    fn load_text(&mut self, text: &str, ctx: &egui::Context) {
        if !import::is_link(text) { return self.load(text.into()) }
        self.fetch += 1; self.fetching = true; self.message = None;
        let (id, link, tx, ctx) = (self.fetch, text.to_string(), self.load_tx.clone(), ctx.clone());
        std::thread::spawn(move || { let _ = tx.send(Load::Link(id, import::download(&link).map_err(|e| format!("{e:#}")))); ctx.request_repaint(); });
    }
    fn open_import(&mut self, text: String) { self.import = Some(text); self.message = None; self.checked = f64::NEG_INFINITY; }
    /// Co 2 sekundy: lista buildów w otwartym oknie importu i nowa wersja wczytanego pliku PoB2.
    fn watch(&mut self, ctx: &egui::Context) {
        if self.source.is_none() && self.import.is_none() { return }
        let now = ctx.input(|i| i.time);
        if now - self.checked >= 2.0 {
            self.checked = now;
            if self.import.is_some() { self.folder = import::folder(); self.builds = self.folder.as_deref().map(import::list).unwrap_or_default(); }
            if let Some(s) = &self.source { self.fresher = Source::of(&s.path).filter(|n| n.stamp != s.stamp); }
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
    }
    fn keep_source(&self) {
        let f = self.dir.join("source.txt");
        let _ = match &self.source { Some(s) => std::fs::write(f, s.text()), None => std::fs::remove_file(f) };
    }
    fn sync(&mut self) {
        if let (Some(t), Some(s)) = (&self.tree, &self.snap) { self.alloc = s.alloc.iter().filter_map(|i| t.by_id.get(i).copied()).collect(); }
    }
    fn set_plan(&mut self, p: Option<Plan>) {
        let find = |ids: Vec<i64>| ids.iter().filter_map(|i| self.tree.as_ref()?.by_id.get(i).copied()).collect::<HashSet<usize>>();
        (self.plan_in, self.plan_out) = p.as_ref().map(|p| (find(p.added()), find(p.removed()))).unwrap_or_default();
        self.plan = p; self.routing = None; self.route_error = None;
    }
    fn take(&mut self, s: Snapshot, first: bool) {
        if first {
            self.base = Some(s.clone()); self.compare = None; self.slot = None; self.view.selected = None;
            if let Some(t) = &self.tree { self.view.start(t, &s.class) }
        }
        self.set_plan(None);
        self.impact.clear(); self.wanted = None; self.near_fresh = true; self.near_left = 1; self.busy = false;
        let slots: HashSet<_> = s.items.iter().map(|i| i.slot.clone()).collect();
        self.mods.retain(|k, _| slots.contains(k));
        if self.slot.as_ref().is_some_and(|x| !slots.contains(x)) { self.slot = None }
        self.snap = Some(s);
        self.sync();
    }
    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(l) = self.loads.try_recv() {
            match l {
                Load::Progress(a, b) => self.progress = Some((a, b)),
                Load::Tree(t) => {
                    self.progress = None; self.load_error = None;
                    if let Some(s) = &self.snap { self.view.start(&t, &s.class) } else { self.view.all() }
                    self.tree = Some(*t); self.sync();
                }
                Load::Atlas(a) => self.art.add(ctx, a),
                Load::Link(id, r) if id == self.fetch && self.fetching => {
                    self.fetching = false;
                    match r { Ok(c) => self.load(c), Err(e) => self.message = Some((e, false)) }
                }
                Load::Link(..) => {}
                Load::Failed(e) => { self.progress = None; self.load_error = Some(e) }
            }
        }
        while let Ok(e) = self.events.try_recv() {
            match e {
                Event::Ready => {
                    self.engine = Engine::Ready;
                    // Najpierw wczytujemy postać z importu (punkt odniesienia), potem ostatnie zmiany.
                    let import = std::fs::read_to_string(self.dir.join("import.txt")).unwrap_or_else(|_| SAMPLE.into());
                    self.restore = std::fs::read_to_string(self.dir.join("build.txt")).ok();
                    let source = std::fs::read_to_string(self.dir.join("source.txt")).ok().and_then(|s| Source::parse(&s));
                    self.load_from(import, source);
                }
                Event::NoEngine(e) => self.engine = Engine::Missing(e),
                Event::Loaded(s) => {
                    self.import = None; self.original = self.pending.clone();
                    self.source = self.pending_source.take(); self.fresher = None; self.checked = f64::NEG_INFINITY;
                    self.keep_source();
                    let _ = std::fs::write(self.dir.join("import.txt"), &self.original);
                    self.take(*s, true);
                    if let Some(c) = self.restore.take() { self.send(Job::Restore(c)) }
                }
                Event::Changed(s) => self.take(*s, false),
                Event::Saved(c) => { let _ = std::fs::write(self.dir.join("build.txt"), c); }
                Event::Export(c) => { ctx.copy_text(c); self.message = Some(("Kod buildu skopiowany. Wkleisz go w PoB2 w Import/Export Build.".into(), true)) }
                Event::Failed(e) => { self.busy = false; self.message = Some((e, false)) }
                Event::Node(id, n) => { self.impact.insert(id, n); }
                Event::Compare(c) => { self.busy = false; self.compare = Some(*c) }
                Event::Near(n, left) => { if self.near_fresh { self.near.clear(); self.near_fresh = false } self.near.extend(n); self.near_left = left; self.near.sort_by(|a, b| gain(b).total_cmp(&gain(a))) }
                Event::Mods(m) => { self.mods.insert(m.slot.clone(), m); }
                // Wynik, który dotarł po „Przerwij”, pomijamy.
                Event::Route(r) if self.routing.is_some() => match r.plan {
                    Some(p) => { self.set_plan(Some(p)); if let Some(t) = &self.tree { let all = &self.plan_in | &self.plan_out; self.view.selected = None; self.view.show(t, &all) } }
                    None => self.routing = Some(*r),
                },
                Event::Route(_) => {}
                Event::RouteFailed(e) => { self.routing = None; self.route_error = Some(e) }
            }
        }
        // Portret klasy wczytujemy dopiero, gdy jest potrzebny.
        if let Some(s) = &self.snap && self.tree.is_some() {
            let n = format!("background-{}", s.class.to_lowercase());
            if !self.art.has(&n) && self.asked.insert(n.clone()) {
                let (d, tx, c) = (self.dir.join("game"), self.load_tx.clone(), ctx.clone());
                std::thread::spawn(move || { if let Ok(a) = tree::read_atlas(&d, &n) { let _ = tx.send(Load::Atlas(a)); c.request_repaint(); } });
            }
        }
    }

    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("PoE2 Planner").font(title(22.0)).color(TITLE));
            ui.add_space(8.0);
            for (t, n) in [(Tab::Gear, "Ekwipunek"), (Tab::Tree, "Drzewko i ascendencja")] {
                let on = self.tab == t;
                if ui.add(egui::Button::new(n).min_size(vec2(0.0, 34.0)).fill(if on { Color32::from_rgb(53, 42, 26) } else { CARD }).stroke(Stroke::new(1.0, if on { GOLD } else { LINE }))).clicked() { self.tab = t }
            }
            ui.add_space(8.0);
            if let Some(s) = &self.snap { ui.label(RichText::new(format!("{}, {}, poziom {}", s.class, s.ascendancy_name, s.level)).color(MUTED)); }
            if self.busy && self.engine == Engine::Ready { ui.spinner(); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ready = self.engine == Engine::Ready;
                if ui.add_enabled(ready, main_button("Importuj postać")).clicked() { self.open_import(String::new()) }
                if ui.add_enabled(ready && self.snap.is_some(), egui::Button::new("Kopiuj kod").min_size(vec2(0.0, 34.0))).clicked() { self.send(Job::Export) }
                if ui.add_enabled(ready && self.base.is_some(), egui::Button::new("Wróć do importu").min_size(vec2(0.0, 34.0))).clicked() { let (c, s) = (self.original.clone(), self.source.clone()); self.load_from(c, s) }
            });
        });
        if let (Some(f), None) = (self.fresher.clone(), &self.import) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Build „{}” został zapisany w PoB2 na nowo.", f.name())).color(UP));
                if ui.add_enabled(!self.busy, egui::Button::new("Wczytaj nową wersję")).on_hover_text("Zmiany zrobione w plannerze znikną.").clicked() { self.load_file(&f.path) }
                if ui.button("Pomiń").clicked() { self.source = Some(f); self.fresher = None; self.keep_source(); }
            });
        }
        if let Some((m, ok)) = &self.message { if self.import.is_none() { ui.label(RichText::new(m).color(if *ok { UP } else { DOWN })); } }
    }

    fn left(&mut self, ui: &mut Ui) {
        let Some(s) = self.snap.clone() else { return };
        head(ui, "Umiejętność");
        for k in &s.skills {
            let main: Vec<_> = k.gems.iter().filter(|g| !g.support).map(|g| format!("{} {}", g.name, g.level)).collect();
            let sup = k.gems.iter().filter(|g| g.support).count();
            let name = if main.is_empty() { k.name.clone() } else { main.join(", ") };
            let r = pick(ui, k.index == s.main, &name, if k.enabled { TEXT } else { MUTED }, &if sup > 0 { format!("+{sup} supp.") } else { String::new() }, MUTED, None)
                .on_hover_text(k.gems.iter().map(|g| format!("{} ({}/{}){}", g.name, g.level, g.quality, if g.enabled { "" } else { ", wyłączony" })).collect::<Vec<_>>().join("\n"));
            if r.clicked() && k.index != s.main { self.send(Job::Skill(k.index)) }
        }
        if s.skills.is_empty() { note(ui, "Ten build nie ma umiejętności.") }
        ui.add_space(12.0);
        if self.tab == Tab::Tree { self.left_tree(ui, &s) } else { self.left_gear(ui, &s) }
    }
    fn left_tree(&mut self, ui: &mut Ui, s: &Snapshot) {
        let mut job = None;
        if let Some(t) = &self.tree {
            head(ui, "Klasa");
            egui::ComboBox::from_id_salt("klasa").width(ui.available_width()).selected_text(&s.class).show_ui(ui, |ui| {
                for c in &t.classes { if ui.selectable_label(c.name == s.class, &c.name).clicked() && c.name != s.class { job = Some(Job::Class(c.name.clone(), c.ascs[0].id.clone())) } }
            });
            head(ui, "Ascendencja");
            egui::ComboBox::from_id_salt("ascendencja").width(ui.available_width()).selected_text(&s.ascendancy_name).show_ui(ui, |ui| {
                for a in t.class(&s.class).into_iter().flat_map(|c| &c.ascs) { if ui.selectable_label(a.id == s.ascendancy, &a.name).clicked() && a.id != s.ascendancy { job = Some(Job::Class(s.class.clone(), a.id.clone())) } }
            });
            ui.add_space(4.0);
            row(ui, "Punkty pasywne", RichText::new(s.points.to_string()).strong());
            row(ui, "Punkty ascendencji", RichText::new(format!("{} z 8", s.asc_points)).strong());
            ui.add_space(8.0);
            head(ui, "Szukaj węzła");
            let w = ui.available_width();
            ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("np. cast speed").desired_width(w).margin(Margin::symmetric(8, 7)));
            let q = self.query.trim().to_lowercase();
            let scene = Scene { tree: t, art: &self.art, alloc: &self.alloc, class: &s.class, asc: &s.ascendancy, plan: &self.plan_in, gone: &self.plan_out };
            self.view.found = if q.chars().count() < 2 { vec![] } else {
                (0..t.nodes.len()).filter(|&i| scene.open(i) && { let (n, st, _) = scene.info(i); n.to_lowercase().contains(&q) || st.iter().any(|x| x.to_lowercase().contains(&q)) }).collect()
            };
            if q.chars().count() >= 2 {
                note(ui, format!("Znalezione: {}, zaznaczone na niebiesko", self.view.found.len()));
                let mut hits: Vec<usize> = self.view.found.iter().copied().filter(|&i| t.nodes[i].kind != Kind::Small).take(6).collect();
                if hits.is_empty() { hits = self.view.found.iter().copied().take(6).collect() }
                for i in hits { if pick(ui, false, scene.info(i).0, TEXT, "", MUTED, None).clicked() { self.view.go(t, i) } }
            }
        }
        if let Some(j) = job { self.send(j) }
    }
    fn left_gear(&mut self, ui: &mut Ui, s: &Snapshot) {
        head(ui, "Ekwipunek");
        note(ui, "Suma wpływu modów na DPS. Kliknij, aby zobaczyć tylko ten przedmiot.");
        for i in &s.items {
            let g = self.mods.get(&i.slot).map(|m| m.mods.iter().map(|x| change(m.base.dps, x.dps)).sum::<f64>());
            let on = self.slot.as_deref() == Some(&i.slot);
            let r = pick(ui, on, &slot_name(&i.slot), TEXT, &g.map_or("…".into(), |g| if g.abs() < 0.0005 { "0%".into() } else { pct(g) }), g.map_or(MUTED, tone), None);
            if r.clicked() { self.slot = if on { None } else { Some(i.slot.clone()) } }
        }
        if s.items.is_empty() { note(ui, "Ten build nie ma przedmiotów.") }
    }

    fn hero(&self, ui: &mut Ui, s: &Snapshot) {
        let b = self.base.as_ref().unwrap_or(s);
        let skill = s.skills.iter().find(|k| k.index == s.main).and_then(|k| k.gems.iter().find(|g| !g.support).map(|g| g.name.clone())).unwrap_or_default();
        let same = b.main == s.main;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("{skill} · DPS")).color(MUTED));
                ui.label(RichText::new(number(s.dps)).font(title(46.0)).color(TEXT));
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(24.0);
                if same {
                    let d = change(s.dps, b.dps);
                    ui.label(RichText::new(if d.abs() < 0.0005 { "Bez zmian".into() } else { format!("{} DPS", pct(d)) }).size(19.0).strong().color(tone(d)));
                    note(ui, format!("po imporcie było {}", number(b.dps)));
                } else { note(ui, "Inna umiejętność niż po imporcie, więc nie porównuję DPS."); }
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            let g = |k: &str| (s.stats.get(k).copied().unwrap_or(0.0), b.stats.get(k).copied().unwrap_or(0.0));
            let pc = |v: f64| format!("{}%", dec(v, 1));
            let ip = |v: f64| format!("{}%", dec(v, 0));
            let cells: [(&str, (f64, f64), &dyn Fn(f64) -> String, bool); 11] = [
                ("Średnie trafienie", g("AverageHit"), &number, same), ("Szybkość", g("Speed"), &|v| format!("{}/s", dec(v, 2)), same), ("Szansa na kryt", g("CritChance"), &pc, same),
                ("Życie", g("Life"), &number, true), ("Energy Shield", g("EnergyShield"), &number, true), ("Mana", g("Mana"), &number, true), ("EHP", g("TotalEHP"), &number, true),
                ("Ogień", g("FireResist"), &ip, true), ("Zimno", g("ColdResist"), &ip, true), ("Błysk.", g("LightningResist"), &ip, true), ("Chaos", g("ChaosResist"), &ip, true),
            ];
            for (n, (v, o), f, cmp) in cells {
                let col = if !cmp || (v - o).abs() < 0.005 { TEXT } else if v > o { UP } else { DOWN };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    note(ui, n);
                    ui.label(RichText::new(f(v)).size(15.0).strong().color(col)).on_hover_text(format!("po imporcie: {}", f(o)));
                });
            }
        });
    }

    fn center(&mut self, ui: &mut Ui) {
        let Some(s) = self.snap.clone() else { return };
        self.hero(ui, &s);
        ui.add_space(8.0);
        if self.tab == Tab::Tree { self.center_tree(ui, &s) } else { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.center_gear(ui, &s)); }
    }
    fn center_tree(&mut self, ui: &mut Ui, s: &Snapshot) {
        let area = ui.available_rect_before_wrap();
        let Some(t) = &self.tree else { return };
        let scene = Scene { tree: t, art: &self.art, alloc: &self.alloc, class: &s.class, asc: &s.ascendancy, plan: &self.plan_in, gone: &self.plan_out };
        let mut click = scene.show(ui, &mut self.view);
        ui.painter().rect_stroke(area, 4.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        egui::Area::new(egui::Id::unique("widok")).order(egui::Order::Middle).fixed_pos(area.right_top() + vec2(-10.0, 10.0)).pivot(egui::Align2::RIGHT_TOP).show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                if ui.button("Ascendencja").clicked() { self.view.middle() }
                if ui.button("Moje węzły").clicked() { self.view.mine(t, &self.alloc) }
                if ui.button("Całe drzewko").clicked() { self.view.all() }
            });
        });
        let focus = self.view.hover.or(self.view.selected).filter(|&i| scene.visible(i));
        let mut ask = None;
        if let Some(i) = focus {
            let n = &t.nodes[i];
            if scene.open(i) && !self.impact.contains_key(&n.id) && self.wanted != Some(n.id) && !self.busy { ask = Some(n.id) }
            let imp = self.impact.get(&n.id);
            let (name, stats, _) = scene.info(i);
            egui::Area::new(egui::Id::unique("opis")).order(egui::Order::Middle).fixed_pos(area.left_bottom() + vec2(10.0, -10.0)).pivot(egui::Align2::LEFT_BOTTOM).show(ui.ctx(), |ui| {
                Frame::new().fill(Color32::from_rgba_unmultiplied(20, 17, 14, 245)).stroke(Stroke::new(1.0, GOLD)).corner_radius(5).inner_margin(Margin::same(14)).show(ui, |ui| {
                    ui.set_width(330.0);
                    ui.label(RichText::new(name).font(title(18.0)).color(TITLE));
                    note(ui, match n.kind { Kind::Small => "Mały węzeł", Kind::Notable => "Notable", Kind::Keystone => "Keystone", Kind::Jewel => "Gniazdo klejnotu", _ => "Start" });
                    for l in stats { ui.label(RichText::new(l).color(Color32::from_rgb(170, 190, 255))); }
                    if scene.open(i) {
                        ui.separator();
                        match imp {
                            None => { ui.horizontal(|ui| { ui.spinner(); note(ui, "Liczę wpływ…") }); }
                            Some(m) if !m.ok => note(ui, "Nie da się tu dojść z Twoich węzłów."),
                            Some(m) => {
                                let one = change(m.one.dps, m.base.dps);
                                let all = change(m.all.dps, m.base.dps);
                                row(ui, if m.alloc { "DPS bez tego węzła" } else { "Sam węzeł, DPS" }, RichText::new(pct(one)).strong().color(tone(one)));
                                if m.cost > 1 { row(ui, if m.alloc { format!("Po usunięciu ({} pkt)", m.cost) } else { format!("Z dojściem ({} pkt)", m.cost) }, RichText::new(pct(all)).strong().color(tone(all))); }
                                for (l, a, b) in [("Życie", m.all.life, m.base.life), ("Energy Shield", m.all.es, m.base.es), ("EHP", m.all.ehp, m.base.ehp)] {
                                    if (a - b).abs() >= 1.0 { row(ui, l, RichText::new(format!("{}{}", if a > b { "+" } else { "" }, number(a - b))).color(tone(a - b))); }
                                }
                            }
                        }
                        let has = self.alloc.contains(&i);
                        if self.view.hover.is_some() { note(ui, if has { "Kliknij, aby usunąć" } else { "Kliknij, aby dodać" }) }
                        else if ui.button(if has { "Usuń" } else { "Dodaj" }).clicked() { click = Some(i) }
                    }
                });
            });
        }
        let toggle = click.filter(|&i| scene.open(i) && !self.busy).map(|i| t.nodes[i].id);
        if let Some(id) = ask { self.wanted = Some(id); self.send(Job::Node(id)) }
        if let Some(id) = toggle { self.send(Job::Toggle(id)) }
    }
    fn center_gear(&mut self, ui: &mut Ui, s: &Snapshot) {
        let sums: HashMap<String, f64> = self.mods.iter().map(|(k, m)| (k.clone(), m.mods.iter().map(|x| change(m.base.dps, x.dps)).sum())).collect();
        match gear::doll(ui, &mut self.look, s, self.slot.as_deref(), &sums, !self.busy) {
            Some(gear::Act::Select(x)) => self.slot = if self.slot.as_ref() == Some(&x) { None } else { Some(x) },
            Some(gear::Act::Unequip(x)) => { self.mods.remove(&x); self.send(Job::Unequip(x)) }
            Some(gear::Act::Set(n)) => self.send(Job::WeaponSet(n)),
            None => {}
        }
        ui.add_space(10.0);
        head(ui, &match &self.slot { Some(x) => format!("Wpływ modyfikatorów: {}", slot_name(x)), None => "Wpływ modyfikatorów na DPS".into() });
        note(ui, "O ile większy jest DPS dzięki temu modowi. Liczy PoB2, porównując postać z modem i bez niego.");
        let mut rows: Vec<(f64, &worker::Mod)> = self.mods.values().flat_map(|m| m.mods.iter().map(|x| (change(m.base.dps, x.dps), x))).filter(|(_, m)| self.slot.as_ref().is_none_or(|x| *x == m.slot)).collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.slot.cmp(&b.1.slot)));
        let max = rows.first().map_or(0.01, |r| r.0.max(0.01));
        let w = ui.available_width() - 60.0;
        let widths = [w * 0.44, w * 0.18, w * 0.13, w * 0.25];
        egui::Grid::new("mody").striped(true).num_columns(4).spacing(vec2(12.0, 9.0)).show(ui, |ui| {
            for (h, w) in ["Modyfikator", "Przedmiot", "DPS", ""].iter().zip(widths) { ui.scope(|ui| { ui.set_width(w); note(ui, *h) }); }
            ui.end_row();
            for (g, m) in rows {
                let ink = if g.abs() < 0.0005 { MUTED } else { TEXT };
                ui.scope(|ui| { ui.set_width(widths[0]); ui.add(egui::Label::new(RichText::new(m.text.replace('\n', " ")).color(ink)).wrap()) });
                note(ui, slot_name(&m.slot));
                ui.label(RichText::new(if g.abs() < 0.0005 { "brak".into() } else { pct(g) }).strong().color(tone(g)));
                let (r, _) = ui.allocate_exact_size(vec2(widths[3], 10.0), egui::Sense::hover());
                if g > 0.0005 { ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2((widths[3] * (g / max) as f32).max(2.0), 10.0)), 2.0, UP); }
                ui.end_row();
            }
        });
        if self.mods.len() < s.items.len() && self.near_left > 0 { ui.horizontal(|ui| { ui.spinner(); note(ui, "Liczę kolejne przedmioty…") }); }
    }

    fn route_panel(&mut self, ui: &mut Ui) {
        head(ui, "Najlepsza droga");
        if let Some(r) = &self.routing {
            note(ui, if r.stage.is_empty() { "Zaczynam…".to_string() } else { format!("{}…", r.stage) });
            ui.add(egui::ProgressBar::new((r.done as f32 / r.total.max(1) as f32).min(1.0)).desired_height(8.0).fill(GOLD));
            if ui.button("Przerwij").clicked() { self.routing = None; self.send(Job::RouteStop) }
            return;
        }
        if let Some(p) = self.plan.clone() { return self.route_result(ui, &p) }
        note(ui, "Podaj, ile masz punktów. Planner poszuka drogi, która najbardziej podniesie DPS wybranej umiejętności.");
        for (label, value, max) in [("Punkty do wydania", &mut self.wish.points, 30), ("Obecne do przeniesienia", &mut self.wish.refund, 10)] {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(egui::DragValue::new(value).range(0..=max).speed(0.1)));
            });
        }
        ui.checkbox(&mut self.wish.keep, "Nie obniżaj życia, ES i EHP");
        ui.checkbox(&mut self.wish.keystones, "Uwzględnij Keystone").on_hover_text("Keystone zmienia zasady działania postaci, np. zabiera całe życie. Przeczytaj jego opis, zanim go weźmiesz.");
        let ready = !self.busy && self.wish.points + self.wish.refund > 0;
        if ui.add_enabled(ready, main_button("Znajdź drogę")).clicked() {
            self.route_error = None;
            self.routing = Some(Route::default());
            self.send(Job::Route(self.wish));
        }
        if let Some(e) = &self.route_error { ui.label(RichText::new(e).color(DOWN)); }
    }
    fn route_result(&mut self, ui: &mut Ui, p: &Plan) {
        let (mut go, mut apply, mut close) = (None, false, false);
        let (new, old) = (p.added().len(), p.removed.len());
        let d = change(p.last.dps, p.base.dps);
        if p.steps.is_empty() {
            note(ui, "Nie znalazłem drogi, która podnosi DPS przy tych ustawieniach. Dodaj punkty albo zmień warunki.");
        } else {
            card(ui, |ui| {
                row(ui, "DPS", RichText::new(format!("{} ({})", number(p.last.dps), pct(d))).strong().color(tone(d)));
                row(ui, "Nowe węzły", RichText::new(new.to_string()).strong());
                if old > 0 { row(ui, "Oddane węzły", RichText::new(old.to_string()).strong()) }
                for (l, a, b) in [("Życie", p.last.life, p.base.life), ("Energy Shield", p.last.es, p.base.es), ("EHP", p.last.ehp, p.base.ehp)] {
                    if (a - b).abs() >= 1.0 { row(ui, l, RichText::new(format!("{}{}", if a > b { "+" } else { "" }, number(a - b))).color(tone(a - b))); }
                }
            });
        }
        ui.horizontal(|ui| {
            if !p.steps.is_empty() && ui.add_enabled(!self.busy, main_button("Zastosuj")).clicked() { apply = true }
            if ui.button("Zmień ustawienia").clicked() { close = true }
        });
        if old > 0 {
            note(ui, "Najpierw oddaj (czerwone):");
            for g in &p.removed { if pick(ui, false, &g.name, TEXT, "−1 pkt", DOWN, None).clicked() { go = Some(g.id) } }
        }
        if !p.steps.is_empty() { note(ui, "Bierz w tej kolejności (niebieskie). Kliknij, aby zobaczyć na drzewku.") }
        let mut before = p.start.dps;
        for (n, x) in p.steps.iter().enumerate() {
            let g = change(x.after.dps, before);
            before = x.after.dps;
            if pick(ui, false, &format!("{}. {}", n + 1, x.name), TEXT, &pct(g), tone(g), Some(&format!("{} pkt, potem {} DPS", x.ids.len(), number(x.after.dps)))).clicked() { go = Some(x.id) }
        }
        if let (Some(id), Some(t)) = (go, &self.tree) && let Some(&i) = t.by_id.get(&id) { self.view.go(t, i) }
        if apply { self.send(Job::RouteApply(p.removed(), p.added())) }
        if close { self.set_plan(None) }
    }
    fn right(&mut self, ui: &mut Ui) {
        if self.snap.is_none() { return }
        if self.tab == Tab::Tree {
            self.route_panel(ui);
            ui.add_space(14.0);
            head(ui, "Najlepsze węzły w pobliżu");
            note(ui, "Zysk DPS wybranej umiejętności, do 7 punktów od Twoich węzłów. Kolejność według zysku na punkt.");
            if self.near_left > 0 { ui.horizontal(|ui| { ui.spinner(); note(ui, "Przeliczam…") }); }
            let mut go = None;
            for n in self.near.iter().filter(|n| change(n.dps, n.base) > 0.0005).take(12) {
                let g = change(n.dps, n.base);
                if pick(ui, false, &n.name, TEXT, &pct(g), UP, Some(&format!("{} pkt, {} na punkt", n.cost, pct(g / n.cost as f64)))).clicked() { go = Some(n.id) }
            }
            if let (Some(id), Some(t)) = (go, &self.tree) && let Some(&i) = t.by_id.get(&id) { self.view.go(t, i) }
            return;
        }
        head(ui, "Porównaj przedmiot");
        note(ui, "W grze najedź na przedmiot i wciśnij Ctrl+C, a tutaj Ctrl+V.");
        let r = ui.add(egui::TextEdit::multiline(&mut self.paste).hint_text("Tekst przedmiotu").desired_rows(4).desired_width(f32::INFINITY));
        if r.changed() && self.paste.contains("Rarity:") { self.compare_raw = self.paste.clone(); self.send(Job::Compare(self.compare_raw.clone())) }
        let Some(c) = self.compare.clone() else { return };
        let mut equip = None;
        gear::tip(ui, &mut self.look, &c.item, ui.available_width(), None);
        card(ui, |ui| {
            for (n, o) in c.slots.iter().enumerate() {
                if n > 0 { ui.separator(); }
                ui.label(RichText::new(slot_name(&o.slot)).strong());
                let d = change(o.dps, c.base.dps);
                row(ui, "DPS", RichText::new(pct(d)).strong().color(tone(d)));
                for (l, a, b) in [("Życie", o.life, c.base.life), ("Energy Shield", o.es, c.base.es), ("EHP", o.ehp, c.base.ehp)] {
                    if (a - b).abs() >= 1.0 { row(ui, l, RichText::new(format!("{}{}", if a > b { "+" } else { "" }, number(a - b))).color(tone(a - b))); }
                }
                if ui.add_enabled(!self.busy, main_button("Załóż w plannerze")).clicked() { equip = Some(o.slot.clone()) }
            }
            if c.slots.is_empty() { note(ui, "Ten przedmiot nie pasuje do żadnego miejsca tej postaci.") }
        });
        if let Some(sl) = equip { let raw = self.compare_raw.clone(); self.compare = None; self.paste.clear(); self.mods.remove(&sl); self.send(Job::Equip(raw, sl)) }
    }

    fn import_window(&mut self, ctx: &egui::Context) {
        let Some(mut code) = self.import.take() else { return };
        let mut keep = true;
        let wait = self.busy || self.fetching;
        let mut open = None;
        let m = egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
            ui.set_width(520.0);
            head(ui, "Importuj postać");
            ui.label(RichText::new("Buildy zapisane w Path of Building 2").strong());
            if self.builds.is_empty() {
                note(ui, "Nie ma jeszcze żadnego. W PoB2 otwórz Import/Export Build, zaloguj się, pobierz postać i zapisz build (Ctrl+S). Pojawi się tutaj sam.");
                if let Some(f) = &self.folder { note(ui, format!("Folder: {}", f.display())) }
            } else {
                egui::ScrollArea::vertical().id_salt("buildy").max_height(230.0).show(ui, |ui| ui.add_enabled_ui(!wait, |ui| {
                    for b in &self.builds {
                        let on = self.source.as_ref().is_some_and(|s| s.path == b.path);
                        if pick(ui, on, &b.name, TEXT, &import::ago(b.time), MUTED, Some(&b.about)).clicked() { open = Some(b.path.clone()) }
                    }
                }));
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Link albo kod buildu").strong());
            note(ui, "Linki: poe.ninja, pobb.in, Maxroll, pob.codes, poe2db.tw, Pastebin, Rentry. Kod: w PoB2 Generate i Copy.");
            egui::ScrollArea::vertical().id_salt("kod").max_height(90.0).show(ui, |ui| ui.add(egui::TextEdit::multiline(&mut code).hint_text("https://… albo kod").desired_rows(3).desired_width(f32::INFINITY)));
            if let Some((m, false)) = &self.message { ui.label(RichText::new(m).color(DOWN)); }
            ui.horizontal(|ui| {
                if ui.add_enabled(!code.trim().is_empty() && !wait, main_button("Wczytaj")).clicked() { self.load_text(code.trim(), ctx) }
                if ui.add_enabled(!wait, egui::Button::new("Przykładowa postać").min_size(vec2(0.0, 34.0))).clicked() { self.load(SAMPLE.into()) }
                if ui.add(egui::Button::new("Anuluj").min_size(vec2(0.0, 34.0))).clicked() { keep = false }
                if wait { ui.spinner(); }
                if self.fetching { note(ui, "Pobieram build…") }
            });
        });
        if let Some(p) = open { self.load_file(&p) }
        if keep && !m.should_close() { self.import = Some(code) } else { self.fetching = false; self.message = None }
    }

    fn setup(&mut self, ui: &mut Ui) -> bool {
        let waiting = matches!(self.engine, Engine::Missing(_)) || self.tree.is_none() || self.snap.is_none();
        if !waiting { return false }
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.22);
            ui.set_max_width(560.0);
            ui.label(RichText::new("PoE2 Planner").font(title(40.0)).color(TITLE));
            ui.add_space(14.0);
            if let Some(e) = self.load_error.clone() {
                ui.label(RichText::new(format!("Nie udało się pobrać danych z gry: {e}")).color(DOWN));
                if ui.button("Spróbuj ponownie").clicked() { self.load_error = None; load_game(self.dir.clone(), false, self.load_tx.clone(), ui.ctx().clone()) }
            } else if let Some((a, b)) = self.progress {
                ui.label("Pobieram drzewko i grafiki z oficjalnego eksportu GGG (tylko za pierwszym razem)");
                ui.add(egui::ProgressBar::new(a as f32 / b.max(1) as f32).desired_width(420.0).fill(GOLD));
            } else if self.tree.is_none() { ui.label("Wczytuję drzewko…"); }
            ui.add_space(10.0);
            match &self.engine {
                Engine::Missing(e) => {
                    let e = e.clone();
                    ui.label("Planner liczy obrażenia silnikiem Path of Building 2, ale nie znalazł go na tym komputerze.");
                    note(ui, "Jeśli masz PoB2, wskaż jego folder. Jeśli nie, zainstaluj go i uruchom planner ponownie.");
                    if !e.is_empty() { ui.label(RichText::new(e).color(DOWN)); }
                    if ui.add(main_button("Wskaż folder PoB2")).clicked() && let Some(p) = rfd::FileDialog::new().set_title("Folder Path of Building 2").pick_folder() {
                        if crate::engine::locate(&p).is_some() {
                            let _ = std::fs::write(self.dir.join("pob.txt"), p.to_string_lossy().as_bytes());
                            self.look.dir(&p); self.engine = Engine::Starting; self.send(Job::Start(p));
                        } else { self.engine = Engine::Missing("W tym folderze nie ma PoB2. Szukaj folderu, w którym leży plik Launch.lua.".into()) }
                    }
                    ui.hyperlink_to("Pobierz Path of Building 2", "https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/releases");
                }
                Engine::Starting => { ui.label("Uruchamiam silnik Path of Building 2…"); }
                Engine::Ready => if let Some((m, _)) = &self.message {
                    ui.label(RichText::new(m).color(DOWN));
                    if ui.button("Wczytaj przykładową postać").clicked() { self.load(SAMPLE.into()) }
                } else if self.tree.is_some() { ui.label("Wczytuję postać…"); },
            }
        });
        true
    }
}
fn gain(n: &Near) -> f64 { change(n.dps, n.base) / n.cost.max(1) as f64 }


impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);
        self.watch(&ctx);
        // Ctrl+V poza polem tekstowym: przedmiot trafia do porównania, kod do importu.
        // Fokus zostaje na ostatnio klikniętym przycisku, więc sprawdzamy tylko pola tekstowe.
        if !ctx.text_edit_focused() && self.engine == Engine::Ready && self.snap.is_some() {
            let text = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None }));
            if let Some(t) = text {
                if self.import.is_some() { self.import = Some(t) }
                else if t.contains("Rarity:") { self.tab = Tab::Gear; self.paste = t.clone(); self.compare_raw = t.clone(); self.send(Job::Compare(t)) }
                else if t.len() > 200 || import::is_link(&t) { self.open_import(t) }
            }
        }
        let bar = Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 10));
        let side = Frame::new().fill(BG).inner_margin(Margin::same(16));
        egui::Panel::bottom("stopka").frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(18, 5))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("This product isn't affiliated with or endorsed by Grinding Gear Games in any way.").size(12.0).color(MUTED));
                if let Some(s) = &self.snap { ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(format!("Obliczenia: Path of Building 2, wersja {}", s.engine)).size(12.0).color(MUTED))); }
            });
        });
        if matches!(self.engine, Engine::Missing(_)) || self.tree.is_none() || self.snap.is_none() {
            egui::CentralPanel::default().frame(side).show(ui, |ui| self.setup(ui));
            return;
        }
        egui::Panel::top("gora").frame(bar).show(ui, |ui| self.top(ui));
        egui::Panel::left("lewy").frame(side).exact_size(260.0).resizable(false).show(ui, |ui| { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.left(ui)); });
        egui::Panel::right("prawy").frame(side).exact_size(310.0).resizable(false).show(ui, |ui| { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.right(ui)); });
        egui::CentralPanel::default().frame(side).show(ui, |ui| self.center(ui));
        self.import_window(&ctx);
    }
}
