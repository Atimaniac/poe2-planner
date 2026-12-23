//! Drzewko pasywne: dane i grafiki z oficjalnego eksportu GGG oraz rysowanie.
use anyhow::{Context, Result};
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

pub const REPO: &str = "https://raw.githubusercontent.com/grindinggear/poe2-skilltree-export/HEAD/";
const ATLASES: [&str; 9] = ["background", "frame", "group-background", "jewel", "line", "skills", "skills-disabled", "mastery-effect-active", "mastery-effect-disabled"];

pub fn files() -> Vec<String> {
    let mut f = vec!["data.json".to_string()];
    let classes = ["druid", "duelist", "huntress", "mercenary", "monk", "ranger", "shadow", "sorceress", "warrior", "witch"];
    for a in ATLASES.iter().map(|a| a.to_string()).chain(classes.iter().map(|c| format!("background-{c}"))) {
        f.push(format!("assets/{a}.json"));
        f.push(format!("assets/{a}.webp"));
    }
    f
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Small, Notable, Keystone, Jewel, Mastery, ClassStart, AscStart }

pub struct Node {
    pub id: i64,
    pub pos: Pos2,
    pub kind: Kind,
    pub name: String,
    pub stats: Vec<String>,
    pub asc: String,
    pub icon: String,
    effect: String,
    needs: Vec<i64>,
    needs_asc: String,
    links: Vec<usize>,
}
struct Edge { a: usize, b: usize, pts: Vec<Pos2> }
pub struct Asc { pub id: String, pub name: String, image: usize }
pub struct Class { pub name: String, pub start: usize, pub ascs: Vec<Asc>, over: HashMap<usize, (String, Vec<String>, String)> }
pub struct Tree { pub nodes: Vec<Node>, edges: Vec<Edge>, pub classes: Vec<Class>, pub by_id: HashMap<i64, usize> }

/// Usuwa znaczniki gry: [Klucz|Tekst] zmienia w Tekst.
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        let Some(j) = rest[i..].find(']') else { break };
        out.push_str(&rest[..i]);
        let inner = &rest[i + 1..i + j];
        out.push_str(inner.rsplit('|').next().unwrap_or(inner));
        rest = &rest[i + j + 1..];
    }
    out + rest
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|s| s.as_str()).map(plain).collect()).unwrap_or_default()
}
fn st(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or("").to_string() }
fn yes(v: &Value, k: &str) -> bool { v[k].as_bool().unwrap_or(false) }

impl Tree {
    pub fn load(dir: &Path) -> Result<Tree> {
        let d: Value = serde_json::from_slice(&std::fs::read(dir.join("data.json"))?).context("Plik drzewka jest uszkodzony")?;
        let src = d["nodes"].as_object().context("Brak węzłów w pliku drzewka")?;
        // Każda ascendencja leży w pliku osobno. Przesuwamy ją do środka drzewka, tak jak robi to gra.
        let mut shift: HashMap<String, Vec2> = HashMap::new();
        let mut offs: HashMap<String, Vec2> = HashMap::new();
        for c in d["classes"].as_array().into_iter().flatten() {
            for a in c["ascendancies"].as_array().into_iter().flatten() {
                offs.insert(st(a, "id"), vec2(a["offsetX"].as_f64().unwrap_or(0.0) as f32, a["offsetY"].as_f64().unwrap_or(0.0) as f32));
            }
        }
        for v in src.values().filter(|v| yes(v, "isAscendancyStart")) {
            let id = st(v, "ascendancyId");
            let p = vec2(v["x"].as_f64().unwrap_or(0.0) as f32, v["y"].as_f64().unwrap_or(0.0) as f32);
            if let Some(o) = offs.get(&id) { shift.insert(id, -(p + *o)); }
        }
        let mut nodes = vec![];
        let mut key: HashMap<&str, usize> = HashMap::new();
        let mut starts: HashMap<usize, usize> = HashMap::new();
        for (k, v) in src {
            let (Some(x), Some(y)) = (v["x"].as_f64(), v["y"].as_f64()) else { continue };
            let asc = st(v, "ascendancyId");
            let pos = pos2(x as f32, y as f32) + shift.get(&asc).copied().unwrap_or(Vec2::ZERO);
            let kind = if v.get("classStartIndex").is_some() { Kind::ClassStart }
                else if yes(v, "isAscendancyStart") { Kind::AscStart }
                else if yes(v, "isMastery") { Kind::Mastery }
                else if yes(v, "isKeystone") { Kind::Keystone }
                else if yes(v, "isJewelSocket") { Kind::Jewel }
                else if yes(v, "isNotable") { Kind::Notable }
                else { Kind::Small };
            for c in v["classStartIndex"].as_array().into_iter().flatten().filter_map(|c| c.as_u64()) { starts.insert(c as usize, nodes.len()); }
            let mut stats = strings(&v["stats"]);
            if let Some(g) = v["grantedSkill"]["typeLine"].as_str() { stats.push(format!("Daje umiejętność: {}", plain(g))); }
            key.insert(k, nodes.len());
            nodes.push(Node {
                id: v["skill"].as_i64().unwrap_or(0), pos, kind, name: plain(&st(v, "name")), stats, asc, icon: st(v, "icon"),
                effect: st(v, "activeEffectImage"),
                needs: v["unlockConstraint"]["nodes"].as_array().into_iter().flatten().filter_map(|n| n.as_i64()).collect(),
                needs_asc: st(&v["unlockConstraint"], "ascendancy"), links: vec![],
            });
        }
        let mut edges = vec![];
        let mut seen = HashSet::new();
        for (k, v) in src {
            let Some(&a) = key.get(k.as_str()) else { continue };
            for o in v["out"].as_array().into_iter().flatten().filter_map(|o| o.as_str()) {
                let Some(&b) = key.get(o) else { continue };
                if nodes[a].kind == Kind::Mastery || nodes[b].kind == Kind::Mastery || nodes[a].asc != nodes[b].asc || !seen.insert((a.min(b), a.max(b))) { continue }
                let w = &src[o];
                let con = v["connections"].as_array().into_iter().flatten().find(|c| c["to"].as_str() == Some(o) || c["to"].as_i64().map(|n| n.to_string()).as_deref() == Some(o));
                let by = shift.get(&nodes[a].asc).copied().unwrap_or(Vec2::ZERO);
                let mid = match con {
                    Some(c) => c["orbitX"].as_f64().zip(c["orbitY"].as_f64()),
                    None if v["group"] == w["group"] && v["orbit"] == w["orbit"] && v["orbit"].as_i64().unwrap_or(0) > 0 => {
                        let g = &d["groups"][v["group"].to_string()];
                        g["x"].as_f64().zip(g["y"].as_f64())
                    }
                    None => None,
                }.map(|(x, y)| pos2(x as f32, y as f32) + by);
                edges.push(Edge { a, b, pts: arc(nodes[a].pos, nodes[b].pos, mid) });
                nodes[a].links.push(b);
                nodes[b].links.push(a);
            }
        }
        let mut classes = vec![];
        for (i, c) in d["classes"].as_array().into_iter().flatten().enumerate() {
            let ascs: Vec<Asc> = c["ascendancies"].as_array().into_iter().flatten().enumerate()
                .map(|(n, a)| Asc { id: st(a, "id"), name: st(a, "name"), image: n + 1 })
                .filter(|a| !a.name.is_empty() && nodes.iter().any(|n| n.asc == a.id)).collect();
            let Some(&start) = starts.get(&i) else { continue };
            if ascs.is_empty() { continue }
            let mut over = HashMap::new();
            for (k, o) in c["overridePairs"].as_object().into_iter().flatten() {
                let o = &d["skillOverrides"][o.to_string().trim_matches('"')];
                if let (Some(&n), true) = (key.get(k.as_str()), o.is_object()) { over.insert(n, (plain(&st(o, "name")), strings(&o["stats"]), st(o, "icon"))); }
            }
            classes.push(Class { name: st(c, "name"), start, ascs, over });
        }
        classes.sort_by(|a, b| a.name.cmp(&b.name));
        let by_id = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        Ok(Tree { nodes, edges, classes, by_id })
    }
    pub fn class(&self, name: &str) -> Option<&Class> { self.classes.iter().find(|c| c.name == name) }
}

fn arc(a: Pos2, b: Pos2, mid: Option<Pos2>) -> Vec<Pos2> {
    use std::f32::consts::{PI, TAU};
    let Some(m) = mid else { return vec![a, b] };
    let (p, q) = ((a - m).angle(), (b - m).angle());
    let mut d = q - p;
    if d > PI { d -= TAU } else if d < -PI { d += TAU }
    let r = (a - m).length();
    let n = ((d.abs() * r / 45.0).ceil() as usize).clamp(2, 40);
    (0..=n).map(|i| m + Vec2::angled(p + d * i as f32 / n as f32) * r).collect()
}

pub struct Atlas { tex: TextureHandle, frames: HashMap<String, (Rect, Vec2)> }
pub struct RawAtlas { name: String, img: egui::ColorImage, frames: HashMap<String, (Rect, Vec2)> }

pub fn read_atlas(dir: &Path, name: &str) -> Result<RawAtlas> {
    let img = image::load_from_memory(&std::fs::read(dir.join(format!("assets/{name}.webp")))?)?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let j: Value = serde_json::from_slice(&std::fs::read(dir.join(format!("assets/{name}.json")))?)?;
    let scale = j["meta"]["scale"].as_str().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.5);
    let mut frames = HashMap::new();
    for (k, f) in j["frames"].as_object().into_iter().flatten() {
        let g = |n: &str| f["frame"][n].as_f64().unwrap_or(0.0) as f32;
        let (w, h) = (size[0] as f32, size[1] as f32);
        let uv = Rect::from_min_max(pos2((g("x") + 0.5) / w, (g("y") + 0.5) / h), pos2((g("x") + g("w") - 0.5) / w, (g("y") + g("h") - 0.5) / h));
        frames.insert(k.clone(), (uv, vec2(g("w"), g("h")) / scale));
    }
    Ok(RawAtlas { name: name.into(), img: egui::ColorImage::from_rgba_unmultiplied(size, &img), frames })
}
pub fn base_atlases() -> &'static [&'static str] { &ATLASES }

#[derive(Default)]
pub struct Art { map: HashMap<String, Atlas> }
impl Art {
    pub fn add(&mut self, ctx: &egui::Context, r: RawAtlas) {
        let mut o = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        if r.name == "background" { o = TextureOptions::LINEAR_REPEAT; }
        let tex = ctx.load_texture(&r.name, r.img, o);
        self.map.insert(r.name, Atlas { tex, frames: r.frames });
    }
    pub fn has(&self, n: &str) -> bool { self.map.contains_key(n) }
}

pub struct View { pub center: Pos2, pub zoom: f32, pub hover: Option<usize>, pub selected: Option<usize>, pub found: Vec<usize>, fit: Option<Rect> }
impl Default for View {
    fn default() -> Self { View { center: Pos2::ZERO, zoom: 0.14, hover: None, selected: None, found: vec![], fit: None } }
}
pub struct Scene<'a> { pub tree: &'a Tree, pub art: &'a Art, pub alloc: &'a HashSet<usize>, pub class: &'a str, pub asc: &'a str, pub plan: &'a HashSet<usize>, pub gone: &'a HashSet<usize> }

impl View {
    pub fn all(&mut self) { self.fit = Some(Rect::from_center_size(Pos2::ZERO, vec2(25600.0, 25600.0))); }
    pub fn middle(&mut self) { self.fit = Some(Rect::from_center_size(Pos2::ZERO, vec2(3300.0, 3300.0))); }
    pub fn start(&mut self, t: &Tree, class: &str) {
        if let Some(c) = t.class(class) {
            let p = t.nodes[c.start].pos.to_vec2();
            self.fit = Some(Rect::from_center_size((p * 1.35).to_pos2(), vec2(5200.0, 5200.0)));
        }
    }
    pub fn mine(&mut self, t: &Tree, alloc: &HashSet<usize>) {
        let mut r = Rect::NOTHING;
        for &i in alloc { r.extend_with(t.nodes[i].pos) }
        if r.is_positive() { self.fit = Some(r.expand(700.0)); }
    }
    /// Pokaż podane węzły, z zapasem na okolicę.
    pub fn show(&mut self, t: &Tree, nodes: &HashSet<usize>) {
        let mut r = Rect::NOTHING;
        for &i in nodes { r.extend_with(t.nodes[i].pos) }
        if !nodes.is_empty() { self.fit = Some(Rect::from_center_size(r.center(), r.size().max(vec2(1800.0, 1800.0)) + vec2(900.0, 900.0))); }
    }
    pub fn go(&mut self, t: &Tree, i: usize) { self.center = t.nodes[i].pos; self.zoom = 0.32; self.selected = Some(i); self.fit = None; }
}

const TITLE: Color32 = Color32::from_rgb(236, 214, 166);

impl Scene<'_> {
    fn has(&self, id: i64) -> bool { self.tree.by_id.get(&id).is_some_and(|i| self.alloc.contains(i)) }
    pub fn visible(&self, i: usize) -> bool {
        let n = &self.tree.nodes[i];
        (n.asc.is_empty() || n.asc == self.asc) && (n.needs.is_empty() || (n.needs_asc == self.asc || n.needs_asc.is_empty()) && n.needs.iter().all(|&k| self.has(k)))
    }
    pub fn open(&self, i: usize) -> bool { self.visible(i) && !matches!(self.tree.nodes[i].kind, Kind::ClassStart | Kind::AscStart | Kind::Mastery) }
    /// Nazwa, statystyki i ikona z poprawką na klasę postaci.
    pub fn info(&self, i: usize) -> (&str, &[String], &str) {
        let n = &self.tree.nodes[i];
        match self.tree.class(self.class).and_then(|c| c.over.get(&i)) {
            Some((name, stats, icon)) => (name, stats, if icon.is_empty() { &n.icon } else { icon }),
            None => (&n.name, &n.stats, &n.icon),
        }
    }
    pub fn path(&self, to: usize) -> Vec<usize> {
        if self.alloc.contains(&to) || !self.open(to) { return vec![] }
        let mut from: HashMap<usize, usize> = HashMap::new();
        let mut q: VecDeque<usize> = VecDeque::from([to]);
        let mut seen = HashSet::from([to]);
        while let Some(u) = q.pop_front() {
            for &w in &self.tree.nodes[u].links {
                if self.alloc.contains(&w) {
                    let mut out = vec![u];
                    let mut k = u;
                    while let Some(&p) = from.get(&k) { out.push(p); k = p; }
                    return out;
                }
                if self.open(w) && seen.insert(w) { from.insert(w, u); q.push_back(w); }
            }
        }
        vec![]
    }

    pub fn show(&self, ui: &mut egui::Ui, v: &mut View) -> Option<usize> {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        if let Some(f) = v.fit.take() { v.center = f.center(); v.zoom = (rect.width() / f.width()).min(rect.height() / f.height()); }
        if resp.dragged() { v.center -= resp.drag_delta() / v.zoom; }
        if let Some(p) = resp.hover_pos() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let f = (scroll * 0.004).exp() * pinch;
            if f != 1.0 {
                let w = v.center + (p - rect.center()) / v.zoom;
                v.zoom = (v.zoom * f).clamp(0.02, 1.2);
                v.center = w - (p - rect.center()) / v.zoom;
            }
        }
        let z = v.zoom;
        let c = v.center;
        let to = |p: Pos2| rect.center() + (p - c) * z;
        v.hover = resp.hover_pos().filter(|_| !resp.dragged()).and_then(|m| {
            let w = c + (m - rect.center()) / z;
            (0..self.tree.nodes.len()).filter(|&i| self.tree.nodes[i].kind != Kind::Mastery && self.visible(i))
                .map(|i| (i, self.tree.nodes[i].pos.distance(w))).filter(|&(i, d)| d < half(self.tree.nodes[i].kind).max(9.0 / z))
                .min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
        });
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(8, 7, 6));
        let world = Rect::from_center_size(c, rect.size() / z).expand(260.0);
        let focus = v.hover.or(v.selected);
        let trail: HashSet<usize> = focus.map(|f| self.path(f)).unwrap_or_default().into_iter().chain(self.plan.iter().copied()).collect();

        if let Some(a) = self.art.map.get("background") {
            let s = 256.0 * z.max(0.25);
            let o = c.to_vec2() * z / s;
            let uv = Rect::from_min_size(o.to_pos2(), rect.size() / s);
            p.image(a.tex.id(), rect, uv, Color32::from_gray(150));
        }
        let quad = |m: &mut Mesh, a: &Atlas, k: &str, pos: Pos2, col: Color32, grow: f32| {
            if let Some((uv, size)) = a.frames.get(k) { m.add_rect_with_uv(Rect::from_center_size(to(pos), *size * z * grow), *uv, col); }
        };
        // Tła grup (masteries)
        for (atlas, pre, lit) in [("mastery-effect-disabled", "masteryEffectInactive", false), ("mastery-effect-active", "masteryEffectActive", true)] {
            let Some(a) = self.art.map.get(atlas) else { continue };
            let mut m = Mesh::with_texture(a.tex.id());
            for (i, n) in self.tree.nodes.iter().enumerate().filter(|(_, n)| n.kind == Kind::Mastery && world.expand(200.0).contains(n.pos)) {
                if self.visible(i) && self.lit(i) == lit {
                    let k = format!("{pre}:{}", n.effect);
                    let k = if a.frames.contains_key(&k) { k } else { a.frames.keys().find(|f| f.ends_with(&n.effect)).cloned().unwrap_or(k) };
                    quad(&mut m, a, &k, n.pos, if lit { Color32::WHITE } else { Color32::from_gray(120) }, 1.0);
                }
            }
            p.add(m);
        }
        // Portret klasy lub ascendencji i pierścień
        if let Some(cl) = self.tree.class(self.class) {
            if let Some(a) = self.art.map.get(&format!("background-{}", cl.name.to_lowercase())) {
                let n = cl.ascs.iter().find(|x| x.id == self.asc).map_or(0, |x| x.image);
                let k = format!("class{}:Class{n}", cl.name);
                let mut m = Mesh::with_texture(a.tex.id());
                quad(&mut m, a, &k, Pos2::ZERO, Color32::from_gray(150), 1.0);
                p.add(m);
            }
            if let Some(a) = self.art.map.get("group-background") {
                let mut m = Mesh::with_texture(a.tex.id());
                quad(&mut m, a, "startNode:MainCircle", Pos2::ZERO, Color32::WHITE, 1.0);
                p.add(m);
                // Złoty znacznik jest na górze obrazka, więc obracamy go do startu klasy.
                let mut m = Mesh::with_texture(a.tex.id());
                quad(&mut m, a, "startNode:MainCircleActive", Pos2::ZERO, Color32::WHITE, 1.0);
                let ang = self.tree.nodes[cl.start].pos.to_vec2().angle() + std::f32::consts::FRAC_PI_2;
                m.rotate(egui::emath::Rot2::from_angle(ang), to(Pos2::ZERO));
                p.add(m);
            }
        }
        // Z daleka ikony mają po kilka pikseli, więc rysujemy czytelny zarys zamiast grafik.
        if z < 0.075 {
            for (state, col, w) in [(0, Color32::from_rgb(74, 66, 54), 1.0), (1, TITLE, 2.0), (2, Color32::from_rgb(240, 200, 110), 2.6)] {
                for e in self.tree.edges.iter().filter(|e| self.visible(e.a) && self.visible(e.b)) {
                    let (x, y) = (self.alloc.contains(&e.a), self.alloc.contains(&e.b));
                    let s = if x && y { 2 } else if (x || trail.contains(&e.a)) && (y || trail.contains(&e.b)) { 1 } else { 0 };
                    if s != state { continue }
                    let k = (e.pts.len() / 5).max(1);
                    let mut l: Vec<Pos2> = e.pts.iter().step_by(k).map(|q| to(*q)).collect();
                    l.push(to(*e.pts.last().unwrap()));
                    p.add(egui::Shape::line(l, egui::Stroke::new(w, col)));
                }
            }
            for (i, n) in self.tree.nodes.iter().enumerate().filter(|(i, n)| n.kind != Kind::Mastery && self.visible(*i)) {
                let r = match n.kind { Kind::Small => 1.5, Kind::Keystone => 4.0, Kind::ClassStart => continue, _ => 2.7 };
                let on = self.alloc.contains(&i);
                let col = if on { Color32::from_rgb(255, 226, 150) } else if n.kind == Kind::Small { Color32::from_rgb(112, 101, 84) } else { Color32::from_rgb(176, 152, 108) };
                p.circle_filled(to(n.pos), if on { r + 1.0 } else { r }, col);
            }
        }
        // Połączenia
        if let Some(a) = self.art.map.get("line").filter(|_| z >= 0.075) {
            for (state, k, tint) in [(0, "line:LineConnectorNormal", 200), (1, "line:LineConnectorIntermediate", 255), (2, "line:LineConnectorActive", 255)] {
                let Some((uv, size)) = a.frames.get(k) else { continue };
                let mut m = Mesh::with_texture(a.tex.id());
                let w = (size.y * 0.5 * z).max(if state == 0 { 1.6 } else { 4.0 });
                for e in &self.tree.edges {
                    if !self.visible(e.a) || !self.visible(e.b) { continue }
                    let (x, y) = (self.alloc.contains(&e.a), self.alloc.contains(&e.b));
                    let s = if x && y { 2 } else if (x || trail.contains(&e.a)) && (y || trail.contains(&e.b)) { 1 } else { 0 };
                    if s != state { continue }
                    if !Rect::from_points(&e.pts).intersects(world) { continue }
                    strip(&mut m, &e.pts, &to, w, *uv, Color32::from_gray(tint));
                }
                p.add(m);
            }
        }
        // Ikony i ramki
        let near = |i: usize| trail.contains(&i) || self.tree.nodes[i].links.iter().any(|l| self.alloc.contains(l) && self.tree.nodes[*l].asc == self.tree.nodes[i].asc);
        let shown: Vec<usize> = (0..self.tree.nodes.len()).filter(|&i| world.contains(self.tree.nodes[i].pos) && self.visible(i) && self.tree.nodes[i].kind != Kind::Mastery).collect();
        for (atlas, suffix, on) in [("skills-disabled", "Inactive", false), ("skills", "Active", true)] {
            let Some(a) = self.art.map.get(atlas).filter(|_| z >= 0.075) else { continue };
            let mut m = Mesh::with_texture(a.tex.id());
            for &i in shown.iter().filter(|&&i| (self.alloc.contains(&i) || trail.contains(&i)) == on) {
                let n = &self.tree.nodes[i];
                let k = match n.kind { Kind::Small => "normal", Kind::Notable => "notable", Kind::Keystone => "keystone", _ => continue };
                quad(&mut m, a, &format!("{k}{suffix}:{}", self.info(i).2), n.pos, Color32::WHITE, 1.0);
            }
            p.add(m);
        }
        if let Some(a) = self.art.map.get("frame").filter(|_| z >= 0.075) {
            let mut m = Mesh::with_texture(a.tex.id());
            for &i in &shown {
                let n = &self.tree.nodes[i];
                let s = if self.alloc.contains(&i) { 2 } else if near(i) { 1 } else { 0 };
                let st = ["Unallocated", "CanAllocate", "Allocated"][s];
                let k = match (n.kind, n.asc.is_empty()) {
                    (Kind::Small, true) => format!("frame:{}", ["PSSkillFrame", "PSSkillFrameHighlighted", "PSSkillFrameActive"][s]),
                    (Kind::Small, false) => format!("frame:AscendancyFrameNormal{st}"),
                    (Kind::Notable, true) => format!("frame:NotableFrame{st}"),
                    (Kind::Notable, false) => format!("frame:AscendancyFrameNotable{st}"),
                    (Kind::Keystone, _) => format!("frame:KeystoneFrame{st}"),
                    (Kind::Jewel, _) => format!("frame:JewelFrame{st}"),
                    (Kind::AscStart, _) => "frame:AscendancyStartNode".into(),
                    _ => continue,
                };
                quad(&mut m, a, &k, n.pos, Color32::WHITE, 1.0);
            }
            p.add(m);
        }
        let ring = |i: usize, col: Color32, w: f32| {
            let n = &self.tree.nodes[i];
            p.circle_stroke(to(n.pos), half(n.kind) * z * 1.12 + 3.0, egui::Stroke::new(w, col));
        };
        for &i in v.found.iter().filter(|i| world.contains(self.tree.nodes[**i].pos)) { ring(i, Color32::from_rgb(111, 208, 255), 2.5) }
        for &i in self.plan.iter().filter(|i| world.contains(self.tree.nodes[**i].pos)) { ring(i, Color32::from_rgb(140, 200, 255), 2.5) }
        for &i in self.gone.iter().filter(|i| world.contains(self.tree.nodes[**i].pos)) { ring(i, Color32::from_rgb(255, 110, 84), 3.0) }
        if let Some(i) = focus { ring(i, Color32::WHITE, 1.5) }
        if z > 0.2 {
            for &i in shown.iter().filter(|&&i| matches!(self.tree.nodes[i].kind, Kind::Notable | Kind::Keystone)) {
                let n = &self.tree.nodes[i];
                let at = to(n.pos + vec2(0.0, half(n.kind) + 8.0));
                let font = egui::FontId::new(13.0, egui::FontFamily::Name("tytul".into()));
                for d in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(0.0, -1.0)] { p.text(at + d, egui::Align2::CENTER_TOP, self.info(i).0, font.clone(), Color32::from_black_alpha(220)); }
                p.text(at, egui::Align2::CENTER_TOP, self.info(i).0, font, Color32::from_rgb(236, 214, 166));
            }
        }
        if v.hover.is_some() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        if resp.clicked() { v.selected = v.hover; return v.hover; }
        None
    }
    /// Tło grupy świeci, gdy wzięty jest któryś notable z tej samej okolicy.
    fn lit(&self, m: usize) -> bool {
        let p = self.tree.nodes[m].pos;
        self.alloc.iter().any(|&i| self.tree.nodes[i].kind == Kind::Notable && self.tree.nodes[i].asc.is_empty() && self.tree.nodes[i].pos.distance(p) < 330.0)
    }
}
fn half(k: Kind) -> f32 { match k { Kind::Small => 46.0, Kind::Notable | Kind::Jewel => 74.0, Kind::Keystone => 105.0, _ => 60.0 } }

fn strip(m: &mut Mesh, pts: &[Pos2], to: &impl Fn(Pos2) -> Pos2, w: f32, uv: Rect, col: Color32) {
    let base = m.vertices.len() as u32;
    let n = pts.len();
    for i in 0..n {
        let d = (pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)]).normalized().rot90();
        let u = egui::lerp(uv.x_range(), i as f32 / (n - 1) as f32);
        for (s, v) in [(-1.0, uv.top()), (1.0, uv.bottom())] {
            m.vertices.push(egui::epaint::Vertex { pos: to(pts[i]) + d * w * s, uv: pos2(u, v), color: col });
        }
        if i > 0 { let b = base + 2 * i as u32; m.add_triangle(b - 2, b - 1, b); m.add_triangle(b - 1, b, b + 1); }
    }
}
