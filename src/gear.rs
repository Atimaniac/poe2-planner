//! Ekwipunek jak w grze: miejsca wokół postaci i dymki przedmiotów.
use crate::ui::{GOLD, LINE, MUTED, TITLE, pct, rarity, slot_name, title, tone};
use crate::worker::{Item, Snapshot};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub enum Act { Select(String), Unequip(String), Set(i64) }

/// Ozdoby dymków z folderu Assets zainstalowanego PoB2. Bez nich dymek rysuje się prościej.
#[derive(Default)]
pub struct Look { assets: Option<PathBuf>, tex: HashMap<String, Option<TextureHandle>> }
impl Look {
    pub fn dir(&mut self, pob: &Path) {
        self.assets = crate::engine::locate(pob).map(|(src, _)| src.join("Assets"));
        self.tex.clear();
    }
    fn get(&mut self, ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
        let dir = self.assets.as_ref()?;
        self.tex.entry(name.into()).or_insert_with(|| {
            let img = image::load_from_memory(&std::fs::read(dir.join(name)).ok()?).ok()?.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            Some(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, &img), egui::TextureOptions::LINEAR))
        }).clone()
    }
}

/// Kolumna, wiersz, szerokość i wysokość miejsca, w kratkach ekwipunku.
const PLACES: [(&str, f32, f32, f32, f32); 19] = [
    ("Weapon 1", 0.0, 0.6, 2.0, 4.0), ("Weapon 2", 6.6, 0.6, 2.0, 4.0), ("Helmet", 3.3, 0.0, 2.0, 2.0), ("Amulet", 5.45, 1.0, 1.0, 1.0),
    ("Body Armour", 3.3, 2.15, 2.0, 3.0), ("Ring 3", 2.15, 2.45, 1.0, 1.0), ("Ring 1", 2.15, 3.6, 1.0, 1.0), ("Ring 2", 5.45, 3.6, 1.0, 1.0),
    ("Gloves", 1.15, 4.75, 2.0, 2.0), ("Boots", 5.45, 4.75, 2.0, 2.0), ("Belt", 3.3, 5.3, 2.0, 1.0),
    ("Flask 1", 1.15, 6.9, 1.0, 2.0), ("Flask 2", 6.45, 6.9, 1.0, 2.0),
    ("Charm 1", 2.65, 6.9, 1.0, 1.0), ("Charm 2", 3.8, 6.9, 1.0, 1.0), ("Charm 3", 4.95, 6.9, 1.0, 1.0),
    ("Charm 4", 2.65, 8.0, 1.0, 1.0), ("Charm 5", 3.8, 8.0, 1.0, 1.0), ("Charm 6", 4.95, 8.0, 1.0, 1.0),
];

pub fn doll(ui: &mut Ui, look: &mut Look, s: &Snapshot, picked: Option<&str>, sums: &HashMap<String, f64>, ready: bool) -> Option<Act> {
    let mut act = None;
    let u = (ui.available_width() / 9.2).clamp(40.0, 54.0);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), u * 9.0), Sense::hover());
    let o = pos2(area.center().x - 4.3 * u, area.top() + 2.0);
    let items: HashMap<&str, &Item> = s.items.iter().map(|i| (i.slot.as_str(), i)).collect();
    // Przełącznik zestawów broni nad bronią, jak w grze.
    for n in 1..=s.weapon_sets.clamp(2, 3) {
        let r = Rect::from_min_size(o + vec2((n - 1) as f32 * 32.0, 0.0), vec2(29.0, u * 0.5));
        let on = n == s.weapon_set;
        let b = ui.interact(r, ui.scope_id().with(("zestaw", n)), Sense::click());
        b.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ready, on, format!("Zestaw broni {n}")));
        let p = ui.painter();
        p.rect(r, 3.0, if on { Color32::from_rgb(53, 42, 26) } else { Color32::from_rgb(22, 19, 16) }, Stroke::new(1.0, if on || b.hovered() { GOLD } else { LINE }), StrokeKind::Inside);
        p.text(r.center(), egui::Align2::CENTER_CENTER, ["I", "II", "III"][n as usize - 1], title(13.0), if on { TITLE } else { MUTED });
        if b.on_hover_text(format!("Zestaw broni {n}")).clicked() && !on && ready { act = Some(Act::Set(n)) }
    }
    let mut rest = vec![];
    for x in &s.slots {
        let item = items.get(x.slot.as_str()).copied();
        match PLACES.iter().find(|p| p.0 == x.pos) {
            Some(&(_, c, r, w, h)) => {
                let rect = Rect::from_min_size(o + vec2(c, r) * u, vec2(w, h) * u);
                if let Some(a) = cell(ui, look, rect, &x.slot, &x.pos, item, picked, sums, ready) { act = Some(a) }
            }
            // Gniazda klejnotów pokazujemy też puste, pozostałe rzadkie miejsca tylko zajęte.
            None if item.is_some() || x.pos.starts_with("Jewel ") => rest.push((x, item)),
            None => {}
        }
    }
    if !rest.is_empty() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(egui::RichText::new("Klejnoty").font(title(14.0)).color(TITLE));
            for (x, item) in rest {
                let (rect, _) = ui.allocate_exact_size(vec2(u, u), Sense::hover());
                if let Some(a) = cell(ui, look, rect, &x.slot, "Jewel", item, picked, sums, ready) { act = Some(a) }
            }
        });
    }
    act
}

#[allow(clippy::too_many_arguments)]
fn cell(ui: &mut Ui, look: &mut Look, rect: Rect, slot: &str, pos: &str, item: Option<&Item>, picked: Option<&str>, sums: &HashMap<String, f64>, ready: bool) -> Option<Act> {
    let resp = ui.interact(rect, ui.scope_id().with(("miejsce", slot)), if item.is_some() { Sense::click() } else { Sense::hover() });
    let label = slot_name(slot);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, match item { Some(i) => format!("{label}: {}", i.name), None => format!("{label}: puste") }));
    let p = ui.painter().with_clip_rect(rect.expand(1.0).intersect(ui.clip_rect()));
    let ink = item.map(|i| rarity(&i.rarity));
    p.rect_filled(rect, 2.0, Color32::from_rgb(10, 9, 8));
    if let Some(c) = ink {
        // Delikatna poświata w kolorze rzadkości, mocniejsza na dole.
        let mut m = egui::Mesh::default();
        for (q, a) in [(rect.left_top(), 0.05), (rect.right_top(), 0.05), (rect.right_bottom(), 0.2), (rect.left_bottom(), 0.2)] { m.colored_vertex(q, c.gamma_multiply(a)); }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(m);
    }
    let on = picked == Some(slot);
    let edge = if on { GOLD } else if resp.hovered() { TITLE } else { match ink { Some(c) => c.gamma_multiply(0.55), None => Color32::from_rgb(74, 61, 44) } };
    p.rect_stroke(rect, 2.0, Stroke::new(if on { 2.0 } else { 1.0 }, edge), StrokeKind::Inside);
    p.rect_stroke(rect.shrink(3.0), 1.0, Stroke::new(1.0, Color32::from_rgb(38, 32, 25)), StrokeKind::Inside);
    let big = rect.width() > 70.0 && rect.height() > 70.0;
    let art = if big && item.is_some() { Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 32.0)) } else { rect };
    shape(&p, art.shrink(art.width().min(art.height()) * 0.16), pos, item.map_or("", |i| &i.kind), ink.map_or(Color32::from_rgb(52, 45, 36), |c| c.lerp_to_gamma(Color32::from_rgb(60, 52, 42), 0.45)));
    if let (Some(i), true, Some(c)) = (item, big, ink) {
        let mut j = egui::text::LayoutJob::simple(i.name.clone(), title(11.5), c, rect.width() - 10.0);
        j.halign = egui::Align::Center;
        j.wrap.max_rows = 2;
        let g = p.layout_job(j);
        p.galley(pos2(rect.center().x, rect.bottom() - 6.0 - g.size().y), g, c);
    }
    let Some(i) = item else { resp.on_hover_text(format!("{label}: puste")); return None };
    let mut act = None;
    if resp.clicked() { act = Some(Act::Select(slot.into())) }
    resp.context_menu(|ui| {
        if ui.add_enabled(ready, egui::Button::new("Zdejmij")).clicked() { act = Some(Act::Unequip(slot.into())); ui.close(); }
    });
    if resp.hovered() && !resp.context_menu_opened() {
        // Dymek obok miejsca: z prawej, a gdy brak miejsca, z lewej.
        let screen = ui.ctx().content_rect();
        let w = 400.0;
        let x = if rect.right() + 8.0 + w <= screen.right() { rect.right() + 8.0 } else { rect.left() - 8.0 - w };
        egui::Area::new(egui::Id::unique("dymek")).order(egui::Order::Tooltip).interactable(false).constrain_to(screen.shrink(4.0)).fixed_pos(pos2(x, rect.top())).show(ui.ctx(), |ui| {
            tip(ui, look, i, w, Some(sums.get(slot).copied()));
        });
    }
    act
}

/// Tekst z kodami kolorów PoB2 (^xRRGGBB, ^7) zamieniony na kolorowy układ.
fn colored(text: &str, font: FontId, width: f32) -> egui::text::LayoutJob {
    let mut j = egui::text::LayoutJob { halign: egui::Align::Center, ..Default::default() };
    j.wrap.max_width = width;
    let base = Color32::from_rgb(200, 200, 200);
    let mut col = base;
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(h) = rest.strip_prefix("^x").and_then(|r| r.get(..6)).and_then(|h| u32::from_str_radix(h, 16).ok()) {
            col = Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8);
            rest = &rest[8..];
            continue;
        }
        if let Some(d) = rest.strip_prefix('^').and_then(|r| r.chars().next()).filter(char::is_ascii_digit) {
            col = match d { '1' => Color32::from_rgb(255, 80, 80), '2' => Color32::from_rgb(80, 255, 80), '3' => Color32::from_rgb(90, 120, 255), '4' => Color32::from_rgb(255, 255, 80), '8' => Color32::from_gray(178), '9' | '0' => Color32::from_gray(110), _ => base };
            rest = &rest[2..];
            continue;
        }
        let n = rest.char_indices().skip(1).find(|c| c.1 == '^').map_or(rest.len(), |c| c.0);
        j.append(&rest[..n], 0.0, egui::TextFormat::simple(font.clone(), col));
        rest = &rest[n..];
    }
    j
}

/// Dymek przedmiotu. sum: wpływ modów na DPS (Some(None) znaczy, że jeszcze się liczy).
pub fn tip(ui: &mut Ui, look: &mut Look, i: &Item, width: f32, sum: Option<Option<f64>>) {
    let ctx = ui.ctx().clone();
    let (kind, line) = match i.tip.header.as_str() { "RELIC" => ("foil", "foil"), "UNIQUE" => ("unique", "unique"), "RARE" => ("rare", "rare"), "MAGIC" => ("magic", "magic"), _ => ("white", "white") };
    let first = i.tip.lines.iter().position(|l| l.sep).unwrap_or(0);
    let (names, body) = i.tip.lines.split_at(first);
    let names: Vec<String> = if names.is_empty() { vec![i.name.clone()] } else { names.iter().map(|l| l.text.clone()).collect() };
    let ink = rarity(&i.rarity);
    let p = ui.painter().clone();
    let heads: Vec<Arc<egui::Galley>> = names.iter().map(|n| { let mut j = colored(n, title(17.0), width - 96.0); for s in &mut j.sections { s.format.color = ink } p.layout_job(j) }).collect();
    enum Row { Text(Arc<egui::Galley>), Sep }
    let mut rows: Vec<Row> = vec![];
    for l in body.iter().skip_while(|l| l.sep) { rows.push(if l.sep { Row::Sep } else { Row::Text(p.layout_job(colored(&l.text, title(14.0), width - 28.0))) }) }
    if let Some(v) = sum {
        rows.push(Row::Sep);
        let (t, c) = match v { None => ("Liczę wpływ na DPS…".into(), MUTED), Some(v) => (format!("Suma wpływu modów na DPS: {}", if v.abs() < 0.0005 { "0%".into() } else { pct(v) }), tone(v)) };
        for (t, c, z) in [(t, c, 14.0), ("Kliknij: tylko te mody. Prawy przycisk: zdejmij.".into(), MUTED, 12.0)] {
            let mut j = egui::text::LayoutJob::simple(t, FontId::proportional(z), c, width - 28.0);
            j.halign = egui::Align::Center;
            rows.push(Row::Text(p.layout_job(j)));
        }
    }
    let text_h: f32 = heads.iter().map(|g| g.size().y).sum();
    let head_h = (text_h + 14.0).max(if heads.len() > 1 { 58.0 } else { 38.0 });
    let body_h: f32 = rows.iter().map(|r| match r { Row::Text(g) => g.size().y + 3.0, Row::Sep => 12.0 }).sum();
    let (rect, _) = ui.allocate_exact_size(vec2(width, head_h + body_h + 18.0), Sense::hover());
    p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(6, 5, 5, 245));
    // Nagłówek: lewy i prawy koniec w stałej szerokości, środek rozciągnięty.
    let run = if i.tip.runic { "runic" } else { "" };
    let parts: Vec<_> = ["left", "middle", "right"].iter().filter_map(|s| look.get(&ctx, &format!("{run}itemsheader{kind}{s}.png"))).collect();
    let head = Rect::from_min_size(rect.min, vec2(width, head_h));
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if let [l, m, r] = &parts[..] {
        let side = head_h * l.resolution_vec2().x / l.resolution_vec2().y;
        p.image(m.id(), Rect::from_min_max(pos2(head.left() + side, head.top()), pos2(head.right() - side, head.bottom())), full, Color32::WHITE);
        p.image(l.id(), Rect::from_min_size(head.min, vec2(side, head_h)), full, Color32::WHITE);
        p.image(r.id(), Rect::from_min_size(pos2(head.right() - side, head.top()), vec2(side, head_h)), full, Color32::WHITE);
    } else {
        p.rect_filled(head, 0.0, ink.gamma_multiply(0.18));
    }
    let mut y = head.center().y - text_h / 2.0;
    for g in heads { let h = g.size().y; p.galley(pos2(rect.center().x, y), g, ink); y += h; }
    y = head.bottom() + 8.0;
    let sep = look.get(&ctx, &format!("itemsseparator{line}.png"));
    for r in rows {
        match r {
            Row::Text(g) => { let h = g.size().y; p.galley(pos2(rect.center().x, y), g, MUTED); y += h + 3.0; }
            Row::Sep => {
                let c = pos2(rect.center().x, y + 5.0);
                match &sep {
                    Some(t) => { p.image(t.id(), Rect::from_center_size(c, vec2(width - 24.0, 8.0)), full, Color32::WHITE); }
                    None => { p.hline(rect.shrink(30.0).x_range(), c.y, Stroke::new(1.0, ink.gamma_multiply(0.5))); }
                }
                y += 12.0;
            }
        }
    }
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, ink.gamma_multiply(0.6)), StrokeKind::Inside);
}

/// Sylwetka rodzaju przedmiotu. Grafik przedmiotów nie ma w eksporcie GGG, więc rysujemy własne kształty.
fn shape(p: &egui::Painter, r: Rect, pos: &str, kind: &str, col: Color32) {
    let place = pos.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
    let k = match (place, kind) { ("Weapon", "") => if pos == "Weapon 2" { "Shield" } else { "Sword" }, ("Weapon", k) => k, _ => place };
    // Proporcje kształtu: długa broń 1:2,4, pas 2:1, reszta mniej więcej kwadrat.
    let ratio = match k { "Shield" | "Buckler" | "Focus" => 0.8, "Belt" => 2.0, "Flask" => 0.5, "Body Armour" => 0.8, "Quiver" => 0.45, _ if place == "Weapon" => 0.4, _ => 1.0 };
    let size = if r.width() / r.height() > ratio { vec2(r.height() * ratio, r.height()) } else { vec2(r.width(), r.width() / ratio) };
    let b = Rect::from_center_size(r.center(), size);
    let at = |x: f32, y: f32| pos2(b.left() + x * b.width(), b.top() + y * b.height());
    let dark = Color32::from_rgb(10, 9, 8);
    let poly = |v: &[(f32, f32)]| { p.add(Shape::convex_polygon(v.iter().map(|q| at(q.0, q.1)).collect(), col, Stroke::NONE)); };
    let line = |v: &[(f32, f32)], w: f32, c: Color32| { p.add(Shape::line(v.iter().map(|q| at(q.0, q.1)).collect::<Vec<Pos2>>(), Stroke::new(w * b.width(), c))); };
    let dot = |x: f32, y: f32, q: f32, c: Color32| { p.circle_filled(at(x, y), q * b.width(), c); };
    let ring = |x: f32, y: f32, q: f32, w: f32| { p.circle_stroke(at(x, y), q * b.width(), Stroke::new(w * b.width(), col)); };
    match k {
        "Helmet" => {
            poly(&[(0.12, 0.55), (0.16, 0.3), (0.32, 0.1), (0.5, 0.04), (0.68, 0.1), (0.84, 0.3), (0.88, 0.55)]);
            poly(&[(0.12, 0.55), (0.42, 0.55), (0.4, 0.95), (0.18, 0.82)]);
            poly(&[(0.88, 0.55), (0.58, 0.55), (0.6, 0.95), (0.82, 0.82)]);
            line(&[(0.2, 0.52), (0.8, 0.52)], 0.07, dark);
        }
        "Body Armour" => {
            poly(&[(0.2, 0.08), (0.36, 0.02), (0.64, 0.02), (0.8, 0.08), (0.78, 0.55), (0.84, 0.97), (0.16, 0.97), (0.22, 0.55)]);
            poly(&[(0.2, 0.08), (0.02, 0.2), (0.04, 0.42), (0.22, 0.38)]);
            poly(&[(0.8, 0.08), (0.98, 0.2), (0.96, 0.42), (0.78, 0.38)]);
            line(&[(0.36, 0.02), (0.5, 0.16), (0.64, 0.02)], 0.05, dark);
            line(&[(0.5, 0.16), (0.5, 0.97)], 0.03, dark);
        }
        "Gloves" => for m in [false, true] {
            let f = |x: f32| if m { 1.0 - x } else { x };
            poly(&[(f(0.08), 0.3), (f(0.42), 0.3), (f(0.4), 0.68), (f(0.12), 0.68)]);
            poly(&[(f(0.1), 0.72), (f(0.42), 0.72), (f(0.46), 0.95), (f(0.04), 0.95)]);
            for (x, t) in [(0.12, 0.14), (0.22, 0.07), (0.32, 0.1)] { line(&[(f(x), 0.34), (f(x), t)], 0.075, col) }
            line(&[(f(0.4), 0.5), (f(0.48), 0.34)], 0.075, col);
        },
        "Boots" => for x in [0.0, 0.5] {
            poly(&[(x + 0.08, 0.08), (x + 0.3, 0.08), (x + 0.3, 0.9), (x + 0.08, 0.9)]);
            poly(&[(x + 0.22, 0.6), (x + 0.36, 0.68), (x + 0.46, 0.8), (x + 0.46, 0.9), (x + 0.22, 0.9)]);
            line(&[(x + 0.06, 0.22), (x + 0.32, 0.22)], 0.035, dark);
        },
        "Belt" => {
            line(&[(0.02, 0.5), (0.98, 0.5)], 0.15, col);
            p.rect_filled(Rect::from_min_max(at(0.36, 0.14), at(0.64, 0.86)), 2.0, col);
            p.rect_filled(Rect::from_min_max(at(0.43, 0.3), at(0.57, 0.7)), 1.0, dark);
        }
        "Ring" => { ring(0.5, 0.62, 0.27, 0.1); poly(&[(0.5, 0.04), (0.68, 0.2), (0.5, 0.38), (0.32, 0.2)]); }
        "Amulet" => { ring(0.5, 0.34, 0.27, 0.05); poly(&[(0.5, 0.55), (0.7, 0.74), (0.5, 0.98), (0.3, 0.74)]); }
        "Flask" => {
            poly(&[(0.38, 0.12), (0.62, 0.12), (0.62, 0.4), (0.38, 0.4)]);
            line(&[(0.3, 0.09), (0.7, 0.09)], 0.12, col);
            dot(0.5, 0.67, 0.44, col);
            dot(0.38, 0.6, 0.09, dark);
        }
        "Charm" => { poly(&[(0.5, 0.18), (0.8, 0.42), (0.68, 0.92), (0.32, 0.92), (0.2, 0.42)]); ring(0.5, 0.13, 0.08, 0.05); dot(0.5, 0.58, 0.12, dark); }
        "Jewel" => { poly(&[(0.3, 0.12), (0.7, 0.12), (0.95, 0.42), (0.5, 0.94), (0.05, 0.42)]); line(&[(0.05, 0.42), (0.95, 0.42)], 0.03, dark); line(&[(0.36, 0.42), (0.5, 0.92), (0.64, 0.42)], 0.03, dark); }
        "Shield" | "Buckler" => { poly(&[(0.06, 0.1), (0.5, 0.02), (0.94, 0.1), (0.9, 0.55), (0.5, 0.98), (0.1, 0.55)]); line(&[(0.5, 0.08), (0.5, 0.9)], 0.04, dark); line(&[(0.12, 0.36), (0.88, 0.36)], 0.04, dark); }
        "Focus" => { dot(0.5, 0.4, 0.4, col); dot(0.5, 0.4, 0.2, dark); dot(0.5, 0.4, 0.11, col); poly(&[(0.36, 0.7), (0.64, 0.7), (0.54, 0.98), (0.46, 0.98)]); }
        "Quiver" => { poly(&[(0.2, 0.28), (0.8, 0.28), (0.7, 0.98), (0.3, 0.98)]); for x in [0.32, 0.5, 0.68] { line(&[(x, 0.3), (x, 0.05)], 0.08, col) } }
        "Bow" | "Crossbow" => {
            let arc: Vec<(f32, f32)> = (0..=16).map(|n| { let t = n as f32 / 16.0; (0.2 + 0.7 * (t * std::f32::consts::PI).sin(), 0.02 + 0.96 * t) }).collect();
            line(&arc, 0.12, col);
            line(&[(0.2, 0.02), (0.2, 0.98)], 0.03, col);
            if k == "Crossbow" { line(&[(0.0, 0.5), (1.0, 0.5)], 0.14, col) }
        }
        "Wand" | "Sceptre" => { poly(&[(0.42, 0.28), (0.58, 0.28), (0.55, 0.95), (0.45, 0.95)]); poly(&[(0.5, 0.04), (0.74, 0.18), (0.5, 0.34), (0.26, 0.18)]); }
        "Staff" | "Warstaff" | "Quarterstaff" | "Spear" => { line(&[(0.5, 0.12), (0.5, 0.99)], 0.12, col); poly(&[(0.5, 0.0), (0.74, 0.13), (0.5, 0.26), (0.26, 0.13)]); }
        k if k.contains("Mace") => { line(&[(0.5, 0.2), (0.5, 0.98)], 0.14, col); poly(&[(0.12, 0.06), (0.88, 0.06), (0.88, 0.28), (0.12, 0.28)]); }
        k if k.contains("Axe") => { line(&[(0.4, 0.04), (0.4, 0.98)], 0.14, col); poly(&[(0.42, 0.1), (0.85, 0.03), (0.98, 0.2), (0.85, 0.37), (0.42, 0.28)]); }
        "Sword" | "Dagger" | "Claw" | "Flail" => sword(&poly, &line),
        k if k.contains("Sword") => sword(&poly, &line),
        // Nieznany rodzaj: neutralny romb zamiast mylącej ikony.
        _ => poly(&[(0.5, 0.2), (0.85, 0.5), (0.5, 0.8), (0.15, 0.5)]),
    }
}
fn sword(poly: &impl Fn(&[(f32, f32)]), line: &impl Fn(&[(f32, f32)], f32, Color32)) {
    poly(&[(0.5, 0.0), (0.62, 0.08), (0.6, 0.72), (0.4, 0.72), (0.38, 0.08)]);
    poly(&[(0.12, 0.72), (0.88, 0.72), (0.88, 0.77), (0.12, 0.77)]);
    poly(&[(0.44, 0.77), (0.56, 0.77), (0.56, 0.96), (0.44, 0.96)]);
    line(&[(0.5, 0.04), (0.5, 0.7)], 0.04, Color32::from_rgb(10, 9, 8));
}
