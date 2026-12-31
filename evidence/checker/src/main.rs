//! offer <config> <latest.json> <latest.json.sig> <platform> [version] [public key] [id]: what this kit's updater offers an app with that config.
//! install <executable> <config> <archive>: this kit's updater puts the archive in place of the installed app.
use nsh_updater::{Config, install::Installation};
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let read = |path: &str| std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    match a[1].as_str() {
        "offer" => {
            let mut raw: serde_json::Value = serde_json::from_slice(&read(&a[2])).unwrap();
            for (at, key) in [(6, "version"), (7, "publicKey"), (8, "id")] {
                if let Some(value) = a.get(at).filter(|v| !v.is_empty()) {
                    raw[key] = value.clone().into();
                }
            }
            let config = Config::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
            match config.check(&read(&a[3]), Some(&read(&a[4])), &a[5]) {
                Ok(Some(found)) => println!("{} {}: offers {} at {} sha256 {}", config.id, config.version, found.version, found.url, found.sha256.unwrap_or_default()),
                Ok(None) => println!("{} {}: nothing newer", config.id, config.version),
                Err(e) => println!("{} {}: refused: {e}", config.id, config.version),
            }
        }
        "install" => {
            let config = read(&a[3]);
            let id = Config::parse(&config).unwrap().id;
            let installed = Installation::of(Path::new(&a[2]), &id, &config).expect("not an installation");
            println!("can install: {}", installed.can_install());
            println!("installed: {}", installed.install(Path::new(&a[4])).unwrap().display());
        }
        other => panic!("{other}?"),
    }
}
