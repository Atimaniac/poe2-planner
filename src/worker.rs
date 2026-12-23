//! Wątek z silnikiem. Najpierw wykonuje polecenia użytkownika, a w wolnych chwilach liczy rankingi.
use crate::engine::{self, Pob};
use eframe::egui;
use serde::Deserialize;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

#[derive(Deserialize, Clone, Default, Debug)]
pub struct Mod { #[serde(default)] pub slot: String, pub text: String, #[serde(default)] pub dps: f64 }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Item { pub name: String, pub rarity: String, #[serde(default)] pub slot: String, #[serde(default)] pub kind: String, #[serde(default)] pub tip: Tip }
/// Dymek przedmiotu: linie z kodami kolorów PoB2.
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Tip { pub header: String, #[serde(default)] pub runic: bool, pub lines: Vec<TipLine> }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct TipLine { #[serde(default)] pub sep: bool, #[serde(default)] pub text: String }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Slot { pub slot: String, pub pos: String }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Gem { pub name: String, pub level: f64, pub quality: f64, pub enabled: bool, pub support: bool }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Skill { pub index: i64, pub name: String, pub enabled: bool, pub gems: Vec<Gem> }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Snapshot {
    pub stats: BTreeMap<String, f64>, pub dps: f64, pub skills: Vec<Skill>, pub items: Vec<Item>, pub alloc: Vec<i64>,
    pub class: String, pub ascendancy: String, pub ascendancy_name: String, pub level: i64, pub main: i64, pub points: i64, pub asc_points: i64, pub engine: String,
    pub slots: Vec<Slot>, pub weapon_set: i64, pub weapon_sets: i64,
}
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Brief { pub dps: f64, pub life: f64, pub es: f64, pub ehp: f64, #[serde(default)] pub slot: String }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct NodeImpact { pub ok: bool, #[serde(default)] pub alloc: bool, #[serde(default)] pub cost: i64, #[serde(default)] pub base: Brief, #[serde(default)] pub one: Brief, #[serde(default)] pub all: Brief }
#[derive(Deserialize, Clone, Debug)]
pub struct Near { pub id: i64, pub name: String, pub cost: i64, pub dps: f64, pub base: f64 }
#[derive(Deserialize)]
struct Step { left: i64, found: Vec<Near> }
#[derive(Deserialize, Clone, Debug)]
pub struct ItemMods { pub slot: String, pub base: Brief, pub mods: Vec<Mod> }
#[derive(Deserialize, Clone, Debug)]
pub struct Compare { pub item: Item, pub base: Brief, pub slots: Vec<Brief> }

/// Najlepsza droga na drzewku: ile punktów wydać, ile obecnych wolno przenieść i czego pilnować.
#[derive(Clone, Copy, Debug)]
pub struct Wish { pub points: i64, pub refund: i64, pub keystones: bool, pub keep: bool }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct RouteStep { pub id: i64, pub name: String, pub ids: Vec<i64>, pub after: Brief }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Gone { pub id: i64, pub name: String }
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Plan { pub base: Brief, pub start: Brief, pub last: Brief, pub steps: Vec<RouteStep>, pub removed: Vec<Gone>, pub count: i64 }
impl Plan {
    pub fn added(&self) -> Vec<i64> { self.steps.iter().flat_map(|s| s.ids.iter().copied()).collect() }
    pub fn removed(&self) -> Vec<i64> { self.removed.iter().map(|g| g.id).collect() }
}
#[derive(Deserialize, Clone, Default, Debug)]
pub struct Route { pub stage: String, pub done: i64, pub total: i64, #[serde(default)] pub plan: Option<Plan> }

pub enum Job { Route(Wish), RouteStop, RouteApply(Vec<i64>, Vec<i64>), Start(PathBuf), Load(String), Restore(String), Skill(i64), Class(String, String), Toggle(i64), Node(i64), Compare(String), Equip(String, String), Unequip(String), WeaponSet(i64), Export }
pub enum Event {
    Ready, NoEngine(String), Loaded(Box<Snapshot>), Changed(Box<Snapshot>), Saved(String), Export(String), Failed(String),
    Node(i64, NodeImpact), Compare(Box<Compare>), Near(Vec<Near>, i64), Mods(ItemMods),
    Route(Box<Route>), RouteFailed(String),
}

pub fn spawn(ctx: egui::Context) -> (Sender<Job>, Receiver<Event>) {
    let (jt, jr) = channel::<Job>();
    let (et, er) = channel::<Event>();
    std::thread::Builder::new().name("silnik".into()).stack_size(64 << 20).spawn(move || run(jr, move |e| { let _ = et.send(e); ctx.request_repaint(); })).expect("wątek silnika");
    (jt, er)
}

fn run(jobs: Receiver<Job>, send: impl Fn(Event)) {
    let mut pob: Option<Pob> = None;
    let mut mods: VecDeque<String> = VecDeque::new();
    let mut near = false;
    let mut stale = false; // rankingi do przeliczenia po zmianie
    let mut live = false;
    let mut route = false; // trwa szukanie drogi
    let mut queue: VecDeque<Job> = VecDeque::new();
    let mut slots: Vec<String> = vec![];
    loop {
        let idle = !(live && (route || stale || near || !mods.is_empty()));
        if queue.is_empty() && idle { match jobs.recv() { Ok(j) => queue.push_back(j), Err(_) => return } }
        while let Ok(j) = jobs.try_recv() { queue.push_back(j) }
        // Z wielu najechań na węzły liczy się tylko ostatnie.
        if let Some(last) = queue.iter().rposition(|j| matches!(j, Job::Node(_))) {
            let mut i = 0;
            queue.retain(|j| { i += 1; !matches!(j, Job::Node(_)) || i - 1 == last });
        }
        let Some(job) = queue.pop_front() else {
            let p = pob.as_ref().unwrap();
            if route {
                match p.call("route_step", 0.15).and_then(|j| Ok(serde_json::from_str::<Route>(&j)?)) {
                    Ok(r) => { route = r.plan.is_none(); send(Event::Route(Box::new(r))) }
                    Err(e) => { route = false; send(Event::RouteFailed(format!("{e:#}"))) }
                }
            } else if stale {
                stale = false;
                mods = slots.iter().cloned().collect();
                near = p.lua_int("near_start", 7).unwrap_or(0) > 0;
                if !near { send(Event::Near(vec![], 0)) }
            } else if let Some(s) = mods.pop_front() {
                if let Ok(Ok(m)) = p.call("mods", s).map(|j| serde_json::from_str::<ItemMods>(&j)) { send(Event::Mods(m)) }
            } else if near {
                match p.call("near_step", 2).map(|j| serde_json::from_str::<Step>(&j)) {
                    Ok(Ok(s)) => { near = s.left > 0; send(Event::Near(s.found, s.left)) }
                    _ => { near = false; send(Event::Near(vec![], 0)) }
                }
            }
            continue;
        };
        if let Job::Start(dir) = &job {
            if pob.is_none() {
                match Pob::start(dir) { Ok(p) => { pob = Some(p); send(Event::Ready) } Err(e) => send(Event::NoEngine(format!("{e:#}"))) }
            }
            continue;
        }
        let Some(p) = pob.as_ref() else { send(Event::Failed("Silnik PoB2 nie jest jeszcze gotowy.".into())); continue };
        let mut fresh = false;
        let r = match job {
            Job::Start(_) => continue,
            Job::Route(w) => {
                match p.call("route_start", (w.points, w.refund, w.keystones, w.keep)) { Ok(_) => route = true, Err(e) => { route = false; send(Event::RouteFailed(format!("{e:#}"))) } }
                continue;
            }
            Job::RouteStop => { route = false; continue }
            Job::RouteApply(gone, new) => p.call("route_apply", (gone, new)),
            Job::Load(_) | Job::Restore(_) => { let (Job::Load(ref code) | Job::Restore(ref code)) = job else { continue }; fresh = matches!(job, Job::Load(_)); let code = code.trim(); (if code.starts_with('<') { Ok(code.to_string()) } else { engine::decode_code(code) }).and_then(|x| p.call("load", x)) }
            Job::Skill(i) => p.call("skill", i),
            Job::Class(c, a) => p.call("class", (c, a)),
            Job::Toggle(id) => p.call("toggle", id),
            Job::Equip(raw, slot) => p.call("equip", (raw, slot)),
            Job::Unequip(slot) => p.call("unequip", slot),
            Job::WeaponSet(n) => p.call("weapon_set", n),
            Job::Node(id) => {
                if let Ok(Ok(n)) = p.call("node", id).map(|j| serde_json::from_str(&j)) { send(Event::Node(id, n)) } else { send(Event::Node(id, NodeImpact::default())) }
                continue;
            }
            Job::Compare(raw) => {
                match p.call("compare", raw).and_then(|j| Ok(serde_json::from_str::<Compare>(&j)?)) { Ok(c) => send(Event::Compare(Box::new(c))), Err(e) => send(Event::Failed(format!("{e:#}"))) }
                continue;
            }
            Job::Export => {
                match p.call("save", ()).and_then(|x| engine::encode_code(&x)) { Ok(c) => send(Event::Export(c)), Err(e) => send(Event::Failed(format!("{e:#}"))) }
                continue;
            }
        };
        match r.and_then(|j| Ok(serde_json::from_str::<Snapshot>(&j)?)) {
            Ok(s) => {
                slots = s.items.iter().map(|i| i.slot.clone()).collect();
                live = true; stale = true; near = false; route = false; mods.clear();
                send(if fresh { Event::Loaded(Box::new(s)) } else { Event::Changed(Box::new(s)) });
                if let Ok(x) = p.call("save", ()).and_then(|x| engine::encode_code(&x)) { send(Event::Saved(x)) }
            }
            Err(e) => send(Event::Failed(format!("{e:#}"))),
        }
    }
}
