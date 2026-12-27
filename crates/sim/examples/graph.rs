//! Writes `docs/graph.md`, a map of the code: what each module is for, what it
//! offers, and which modules it uses. Reading it is much cheaper than reading
//! the code.
//!
//!     cargo run -p dl-sim --example graph             writes the file
//!     cargo run -p dl-sim --example graph -- --check  fails if it is out of date

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

struct Module {
    about: String,
    lines: usize,
    uses: BTreeSet<String>,
    types: Vec<String>,
    functions: Vec<String>,
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut all = BTreeMap::new();
    for part in ["sim", "game"] {
        let folder = root.join("crates").join(part).join("src");
        for file in std::fs::read_dir(folder).expect("the source folder") {
            let path = file.expect("a readable folder").path();
            if path.extension().is_some_and(|e| e == "rs") {
                let name = path.file_stem().expect("a name").to_string_lossy();
                let text = std::fs::read_to_string(&path).expect("a readable file");
                all.insert(format!("{part}/{name}"), text);
            }
        }
    }
    let names: Vec<String> = all.keys().cloned().collect();
    let modules: BTreeMap<&String, Module> = all
        .iter()
        .map(|(name, text)| (name, read(name, text, &names)))
        .collect();

    let new = write(&modules, &all["sim/game"]);
    let path = root.join("docs/graph.md");
    if std::env::args().any(|a| a == "--check") {
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        if old.replace("\r\n", "\n") != new {
            eprintln!("docs/graph.md is out of date. Run: cargo run -p dl-sim --example graph");
            std::process::exit(1);
        }
    } else {
        std::fs::write(&path, new).expect("docs/graph.md can be written");
    }
}

fn read(name: &str, text: &str, names: &[String]) -> Module {
    // Tests at the end of a file aren't part of what it offers.
    let text = text.split("#[cfg(test)]\nmod ").next().unwrap_or(text);
    let part = name.split('/').next().unwrap_or_default();
    let mut m = Module {
        about: String::new(),
        lines: text.lines().count(),
        uses: BTreeSet::new(),
        types: Vec::new(),
        functions: Vec::new(),
    };
    for line in text.lines().map_while(|l| l.strip_prefix("//!")) {
        if line.trim().is_empty() {
            break;
        }
        m.about = format!("{} {}", m.about, line.trim());
    }
    for other in names {
        let (p, short) = other.split_once('/').expect("a part and a name");
        let path = if p == part { "crate" } else { "dl_sim" };
        if other != name && text.contains(&format!("{path}::{short}::")) {
            m.uses.insert(other.clone());
        }
    }
    for line in text.lines() {
        let line = line.trim_start();
        let Some(line) = line
            .strip_prefix("pub ")
            .or_else(|| line.strip_prefix("pub(crate) "))
        else {
            continue;
        };
        let mut words = line.split(|c: char| !(c.is_alphanumeric() || c == '_'));
        let (kind, item) = (words.next(), words.next().unwrap_or_default());
        match kind {
            Some("struct" | "enum" | "trait") => m.types.push(item.to_owned()),
            Some("fn") if !m.functions.iter().any(|f| f == item) => {
                m.functions.push(item.to_owned())
            }
            _ => {}
        }
    }
    m
}

fn write(modules: &BTreeMap<&String, Module>, game: &str) -> String {
    let mut out = String::from(
        "# Map of the code\n\nMade by `cargo run -p dl-sim --example graph`. Don't edit it by hand.\n\n\
         `sim` is the game without graphics, `game` is the window. In both, most functions are\n\
         methods on `Game` or `Play`, split over modules by subject.\n\n",
    );
    for (name, m) in modules {
        let _ = writeln!(out, "## {name} ({} lines)\n", (m.lines + 25) / 50 * 50);
        let _ = writeln!(out, "{}\n", m.about.trim());
        let list = |out: &mut String, what: &str, items: Vec<&str>| {
            if !items.is_empty() {
                let _ = writeln!(out, "- {what}: {}", items.join(", "));
            }
        };
        list(&mut out, "types", m.types.iter().map(|s| &**s).collect());
        list(
            &mut out,
            "functions",
            m.functions.iter().map(|s| &**s).collect(),
        );
        list(&mut out, "uses", m.uses.iter().map(|s| &**s).collect());
        let by = modules.iter().filter(|(_, o)| o.uses.contains(*name));
        list(&mut out, "used by", by.map(|(n, _)| n.as_str()).collect());
        out.push('\n');
    }
    out.push_str(
        "## Commands\n\nEvery change a player or computer nation can make (`sim/game`):\n\n",
    );
    let body = game.split("pub enum Command {").nth(1).unwrap_or_default();
    let body = body.split("\n}").next().unwrap_or_default();
    let commands: Vec<&str> = body
        .lines()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| l.starts_with(char::is_uppercase))
        .map(|l| l.trim_end_matches([' ', '{', ',']))
        .map(|l| l.split([' ', '(']).next().unwrap_or(l))
        .collect();
    let _ = writeln!(out, "{}", commands.join(", "));
    out
}
