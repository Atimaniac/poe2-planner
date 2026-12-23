#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;
mod gear;
mod import;
#[cfg(debug_assertions)]
mod sample;
mod tree;
mod ui;
mod worker;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--test") { test(&args[2], args.get(3)); return Ok(()) }
    // Sprawdzenie szukania drogi: poe2-planner --route <folder PoB2> <punkty> <do przeniesienia> [plik z kodem]
    if args.get(1).map(String::as_str) == Some("--route") { route(&args[2], &args[3], &args[4], args.get(5)); return Ok(()) }
    // Sprawdzenie importu z linku: poe2-planner --link <adres> [plik na XML]
    if args.get(1).map(String::as_str) == Some("--link") {
        match import::download(&args[2]).and_then(|c| if c.starts_with('<') { Ok(c) } else { engine::decode_code(&c) }) { Ok(x) => { println!("pobrano, {} znaków XML", x.len()); if let Some(f) = args.get(3) { std::fs::write(f, x).expect("zapis") } } Err(e) => println!("błąd: {e:#}") }
        return Ok(());
    }
    #[cfg(debug_assertions)]
    if args.get(1).map(String::as_str) == Some("--make-sample") { sample::make(&args[2]); return Ok(()) }
    let o = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("PoE2 Planner").with_inner_size([1440.0, 900.0]).with_min_inner_size([1000.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native("PoE2 Planner", o, Box::new(|cc| Ok(Box::new(ui::App::new(cc)))))
}

/// Sprawdzenie szukania drogi bez okna. ROUTE_WIDTH: ile dróg trzymać naraz, ROUTE_FREE: bez pilnowania życia i EHP.
fn route(dir: &str, points: &str, refund: &str, code: Option<&String>) {
    let code = code.map(|f| std::fs::read_to_string(f).expect("plik z kodem")).unwrap_or_else(|| include_str!("../assets/sample.txt").into());
    let p = engine::Pob::start(std::path::Path::new(dir)).expect("start silnika");
    let xml = if code.trim_start().starts_with('<') { code } else { engine::decode_code(&code).expect("kod") };
    let s: worker::Snapshot = serde_json::from_str(&p.call("load", xml).expect("wczytanie")).expect("odpowiedź");
    let n = |x: &str| x.parse::<i64>().expect("liczba");
    let keep = std::env::var_os("ROUTE_FREE").is_none();
    let width = std::env::var("ROUTE_WIDTH").ok().map(|w| n(&w));
    p.call("route_start", (n(points), n(refund), false, keep, width)).expect("start drogi");
    let t = std::time::Instant::now();
    let mut stage = String::new();
    let plan = loop {
        let r: worker::Route = serde_json::from_str(&p.call("route_step", 0.15).expect("krok")).expect("krok");
        if let Some(x) = r.plan { break x }
        if r.stage != stage { println!("{:>6.1} s  {} ({})", t.elapsed().as_secs_f64(), r.stage, r.total); stage = r.stage; }
    };
    println!("{:>6.1} s  gotowe, {} obliczeń", t.elapsed().as_secs_f64(), plan.count);
    println!("DPS {:.0} -> {:.0}, życie {:.0} -> {:.0}, ES {:.0} -> {:.0}, EHP {:.0} -> {:.0}", plan.base.dps, plan.last.dps, plan.base.life, plan.last.life, plan.base.es, plan.last.es, plan.base.ehp, plan.last.ehp);
    for g in &plan.removed { println!("  - {}", g.name) }
    for x in &plan.steps { println!("  + {} ({} pkt) DPS {:.0}", x.name, x.ids.len(), x.after.dps) }
    let a: worker::Snapshot = serde_json::from_str(&p.call("route_apply", (plan.removed(), plan.added())).expect("zastosowanie")).expect("zastosowanie");
    println!("po zastosowaniu: DPS {:.0}, punkty {} -> {}", a.dps, s.points, a.points);
    assert_eq!(a.points, s.points + plan.added().len() as i64 - plan.removed.len() as i64);
    assert!(a.points <= s.points + n(points) && plan.removed.len() as i64 <= n(refund));
    assert!(plan.added().iter().all(|i| a.alloc.contains(i)) && plan.removed().iter().all(|i| !a.alloc.contains(i)));
}

const FLASK: &str = "Item Class: Life Flasks\nRarity: Normal\nUltimate Life Flask\n--------\nItem Level: 80\n";
const UNIQUE: &str = "Item Class: Belts\nRarity: Unique\nHeadhunter\nHeavy Belt\n--------\nItem Level: 80\n--------\n+50 to maximum Life\n+30 to Strength\n";
/// Sprawdzenie silnika bez okna: poe2-planner --test <folder PoB2> [plik z kodem]
fn test(dir: &str, code: Option<&String>) {
    let code = code.map(|f| std::fs::read_to_string(f).expect("plik z kodem")).unwrap_or_else(|| include_str!("../assets/sample.txt").into());
    let t = std::time::Instant::now();
    let p = engine::Pob::start(std::path::Path::new(dir)).expect("start silnika");
    println!("silnik gotowy po {:?}", t.elapsed());
    let read = || if code.trim_start().starts_with('<') { code.clone() } else { engine::decode_code(&code).expect("kod") };
    let xml = read();
    let s: worker::Snapshot = serde_json::from_str(&p.call("load", xml).expect("wczytanie")).expect("odpowiedź");
    println!("{} / {} poziom {}, DPS {:.0}, punkty {}+{}, przedmioty {}, po {:?}", s.class, s.ascendancy_name, s.level, s.dps, s.points, s.asc_points, s.items.len(), t.elapsed());
    let c: worker::Compare = serde_json::from_str(&p.call("compare", "Item Class: Wands\nRarity: Rare\nTest\nWithered Wand\n--------\nItem Level: 80\n--------\n90% increased Spell Damage\n").expect("porównanie")).expect("porównanie");
    for o in &c.slots { println!("porównanie {} w {}: DPS {:.0} -> {:.0}", c.item.name, o.slot, c.base.dps, o.dps); }
    for (cl, a) in [("Witch", "Lich"), ("Monk", "Invoker"), ("Sorceress", "Stormweaver")] {
        let n: worker::Snapshot = serde_json::from_str(&p.call("class", (cl, a)).expect("klasa")).expect("klasa");
        println!("klasa {} / {} DPS {:.0}, punkty {}", n.class, n.ascendancy_name, n.dps, n.points);
    }
    assert!(engine::decode_code("abc").is_err() && p.call("compare", "bzdura").is_err());
    let back: worker::Snapshot = serde_json::from_str(&p.call("load", read()).unwrap()).unwrap();
    println!("ponowne wczytanie: DPS {:.0} (różnica {:.3})", back.dps, back.dps - s.dps);
    // Ekwipunek: każdy przedmiot ma dymek, zdjęcie i założenie wraca do tego samego DPS.
    println!("miejsca: {}", s.slots.iter().map(|x| x.pos.as_str()).collect::<Vec<_>>().join(", "));
    for i in &s.items { assert!(i.tip.lines.len() > 2, "pusty dymek: {}", i.slot) }
    for l in s.items.iter().filter(|i| i.slot == "Body Armour").flat_map(|i| &i.tip.lines) { println!("  | {}", if l.sep { "---" } else { &l.text }) }
    let set2: worker::Snapshot = serde_json::from_str(&p.call("weapon_set", 2).expect("zestaw 2")).unwrap();
    assert!(set2.weapon_set == 2 && set2.slots.iter().any(|x| x.slot == "Weapon 1 Swap" && x.pos == "Weapon 1"));
    p.call("weapon_set", 1).expect("zestaw 1");
    let off: worker::Snapshot = serde_json::from_str(&p.call("unequip", "Weapon 1").expect("zdjęcie")).unwrap();
    assert!(off.items.iter().all(|i| i.slot != "Weapon 1") && off.slots.iter().any(|x| x.slot == "Weapon 1"));
    println!("bez broni: DPS {:.0}", off.dps);
    for raw in [FLASK, UNIQUE] {
        let c: worker::Compare = serde_json::from_str(&p.call("compare", raw).expect("porównanie")).unwrap();
        println!("{} ({}) pasuje do: {}", c.item.name, c.item.tip.header, c.slots.iter().map(|x| x.slot.as_str()).collect::<Vec<_>>().join(", "));
        assert!(c.item.tip.lines.len() > 2 && !c.slots.is_empty());
        let e: worker::Snapshot = serde_json::from_str(&p.call("equip", (raw, c.slots[0].slot.clone())).expect("założenie")).unwrap();
        assert!(e.items.iter().any(|i| i.slot == c.slots[0].slot));
        let m: worker::ItemMods = serde_json::from_str(&p.call("mods", c.slots[0].slot.clone()).expect("mody")).expect("mody bez linii");
        assert_eq!(m.slot, c.slots[0].slot);
    }
    let again: worker::Snapshot = serde_json::from_str(&p.call("load", read()).unwrap()).unwrap();
    assert!((again.dps - s.dps).abs() < 0.01);
    for i in &s.items {
        let m: worker::ItemMods = serde_json::from_str(&p.call("mods", i.slot.clone()).expect("mody")).expect("mody");
        for x in m.mods { println!("  {:<10} {:<48} {:+.1}% DPS", i.slot, x.text, (m.base.dps / x.dps - 1.0) * 100.0) }
    }
}
