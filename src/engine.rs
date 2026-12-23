//! Silnik PoB2 uruchomiony w osobnym wątku. Okno wysyła zadania i nigdy na nie nie czeka.
use anyhow::{Context, Result, anyhow};
use base64::Engine as _;
use mlua::{Function, Lua, Table};
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct Pob {
    lua: Lua,
}

fn text(e: mlua::Error) -> anyhow::Error {
    // Z błędu Lua pokazujemy pierwszą linię, bez śladu stosu.
    let s = e.to_string();
    let s = s.strip_prefix("runtime error: ").unwrap_or(&s);
    anyhow!("{}", s.lines().next().unwrap_or("błąd silnika"))
}

pub fn inflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let z = flate2::read::ZlibDecoder::new(data).take(64 << 20).read_to_end(&mut out);
    if z.is_err() {
        out.clear();
        flate2::read::DeflateDecoder::new(data).take(64 << 20).read_to_end(&mut out)?;
    }
    Ok(out)
}

/// Kod z PoB2 (base64 + zlib) zamieniony na XML.
pub fn decode_code(code: &str) -> Result<String> {
    let c: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if c.starts_with("http") {
        return Err(anyhow!("To jest link, a nie kod buildu."));
    }
    let c = c.replace('-', "+").replace('_', "/");
    let raw = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(c.trim_end_matches('='))
        .map_err(|_| anyhow!("To nie jest poprawny kod PoB2."))?;
    let xml = String::from_utf8(inflate(&raw).map_err(|_| anyhow!("Kod PoB2 jest ucięty lub uszkodzony."))?)?;
    if !xml.contains("<PathOfBuilding2") {
        return Err(anyhow!("Ten kod nie jest buildem z Path of Exile 2."));
    }
    Ok(xml)
}

pub fn encode_code(xml: &str) -> Result<String> {
    use std::io::Write;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(xml.as_bytes())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(z.finish()?).replace('+', "-").replace('/', "_"))
}

/// Czy w tym folderze leży PoB2. Zwraca folder ze skryptami i ścieżkę bibliotek Lua względem niego.
pub fn locate(dir: &Path) -> Option<(PathBuf, &'static str)> {
    for (s, l) in [("", "lua"), ("src", "../runtime/lua"), ("", "../runtime/lua")] {
        let src = dir.join(s);
        let lib = src.join(l);
        if src.join("Launch.lua").is_file() && src.join("Modules/Build.lua").is_file() && lib.join("xml.lua").is_file() {
            return Some((src, l));
        }
    }
    None
}

impl Pob {
    pub fn start(dir: &Path) -> Result<Pob> {
        let (src, lib) = locate(dir).context("W tym folderze nie ma Path of Building 2")?;
        // Biblioteki wskazujemy względnie, bo Lua na Windows gubi polskie znaki w pełnych ścieżkach.
        let src = std::path::absolute(src)?;
        // PoB2 czyta swoje pliki ścieżkami względnymi, a sam planner używa tylko bezwzględnych.
        std::env::set_current_dir(&src)?;
        // LuaJIT z biblioteką jit i debug: tego wymaga PoB2.
        let lua = unsafe { Lua::unsafe_new() };
        let g = lua.globals();
        let package: Table = g.get("package").map_err(text)?;
        let old: String = package.get("path").map_err(text)?;
        package.set("path", format!("{lib}/?.lua;{lib}/?/init.lua;./?.lua;{old}")).map_err(text)?;
        g.set("__inflate", lua.create_function(|lua, d: mlua::LuaString| lua.create_string(inflate(&d.as_bytes()).unwrap_or_default())).map_err(text)?).map_err(text)?;
        let t0 = std::time::Instant::now();
        g.set("__clock", lua.create_function(move |_, ()| Ok(t0.elapsed().as_millis() as f64)).map_err(text)?).map_err(text)?;
        g.set("__simplegraphic", include_str!("simplegraphic.lua").trim_start_matches("#@")).map_err(text)?;
        lua.load(include_str!("host.lua")).set_name("host").exec().map_err(text)?;
        let wrapper = std::fs::read_to_string("HeadlessWrapper.lua").unwrap_or_else(|_| include_str!("wrapper.lua").into());
        let wrapper = wrapper.strip_prefix("#@").unwrap_or(&wrapper).to_string();
        lua.load(wrapper).set_name("@HeadlessWrapper.lua").exec().map_err(text)?;
        let tools: Table = lua.load(include_str!("bridge.lua")).set_name("bridge").eval().map_err(text)?;
        let route: Function = lua.load(include_str!("route.lua")).set_name("route").eval().map_err(text)?;
        route.call::<()>((lua.globals().get::<Table>("P").map_err(text)?, tools)).map_err(text)?;
        Ok(Pob { lua })
    }

    pub fn call<A: mlua::IntoLuaMulti>(&self, name: &str, args: A) -> Result<String> {
        let p: Table = self.lua.globals().get("P").map_err(text)?;
        let f: Function = p.get(name).map_err(text)?;
        f.call::<String>(args).map_err(text)
    }
}
impl Pob {
    pub fn lua_int(&self, name: &str, arg: i64) -> Result<i64> {
        let p: Table = self.lua.globals().get("P").map_err(text)?;
        p.get::<Function>(name).map_err(text)?.call::<i64>(arg).map_err(text)
    }
}
