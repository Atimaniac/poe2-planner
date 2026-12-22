//! Tworzy przykładową postać wbudowaną w program (assets/sample.txt).
use crate::engine::{Pob, encode_code};
pub fn make(dir: &str) {
    let p = Pob::start(std::path::Path::new(dir)).expect("silnik");
    p.call("new", ("Sorceress", "Sorceress1", 90)).expect("klasa");
    let items = [
        ("Weapon 1", "Withered Wand", "78% increased Spell Damage\n+4 to Level of all Fire Spell Skills\n18% increased Cast Speed"),
        ("Weapon 2", "Twig Focus", "+45 to maximum Energy Shield\n46% increased Critical Hit Chance for Spells\n52% increased Spell Damage"),
        ("Amulet", "Lapis Amulet", "+2 to Level of all Spell Skills\n+38 to Intelligence\n14% increased Cast Speed"),
        ("Ring 1", "Sapphire Ring", "26% increased Fire Damage\n+82 to maximum Life\n+34% to Fire Resistance"),
        ("Ring 2", "Ruby Ring", "24% increased Cold Damage\n+31% to Lightning Resistance\n15% increased Cast Speed"),
        ("Helmet", "Twig Circlet", "+88 to maximum Life\n+38% to Fire Resistance\n28% increased Critical Hit Chance"),
        ("Body Armour", "Tattered Robe", "+112 to maximum Life\n+148 to maximum Energy Shield\n+41% to Cold Resistance"),
        ("Gloves", "Torn Gloves", "31% increased Critical Damage Bonus\n+35% to Cold Resistance\n+64 to maximum Life"),
        ("Boots", "Straw Sandals", "30% increased Movement Speed\n+39% to Lightning Resistance\n+71 to maximum Life"),
        ("Belt", "Rawhide Belt", "+94 to maximum Life\n+36% to Lightning Resistance\n+30% to Fire Resistance"),
    ];
    // Zmyślone nazwy, bez polskich liter: PoB2 zamienia je na "??".
    let names = ["Ember Song", "Dusk Ward", "Ash Pendant", "Frost Loop", "Cinder Band", "Rune Crown", "Storm Shroud", "Spell Grasp", "Gale Stride", "Oath Cord"];
    for ((slot, base, mods), name) in items.iter().zip(names) {
        let raw = format!("Rarity: RARE\n{name}\n{base}\nItem Level: 80\nImplicits: 0\n{mods}\n");
        if let Err(e) = p.call("equip", (raw, *slot)) { eprintln!("{slot}: {e}") }
    }
    for g in ["Fireball 20/20  1\nRapid Casting I 1/0  1\nPinpoint Critical 1/0  1\n", "Comet 20/20  1\nRapid Casting I 1/0  1\n", "Spark 20/20  1\nControlled Destruction 1/0  1\n"] {
        if let Err(e) = p.call("gems", g) { eprintln!("{g}: {e}") }
    }
    let ids: Vec<i64> = vec![18086, 24655, 61338, 51184, 3823, 48565, 10295, 19125, 5501, 36302, 14934, 44293, 38535, 58016, 8867, 39204, 12882, 38578];
    p.call("take", ids).expect("węzły");
    p.call("skill", 1).expect("umiejętność");
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/sample.txt"), encode_code(&p.call("save", ()).unwrap()).unwrap()).unwrap();
}
