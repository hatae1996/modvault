//! Prints what the app sees in a vault: `cargo run --example inspect -- E:\ModVault`
use modcore::{steam, vault};

fn main() {
    let path = std::env::args().nth(1).expect("금고 경로를 넣어 주세요");
    let v = vault::load(std::path::Path::new(&path)).expect("금고를 읽지 못했어요");
    let libs = steam::steam_root().map(|r| steam::library_folders(&r)).unwrap_or_default();
    println!("{} ({})", v.info.name, v.info.id);
    for g in &v.games {
        let app = steam::find_app(&libs, g.def.steam_app_id, g.def.install_dir.as_deref());
        println!("\n[{}] {}  설치: {:?}", g.def.id, g.def.name, app.as_ref().map(|a| (&a.path, &a.build_id)));
        for e in &g.errors {
            println!("  ! {e}");
        }
        for m in &g.mods {
            match vault::mod_files(m) {
                Ok(f) => println!("  - {} v{} ({}개 파일)", m.manifest.name, m.manifest.version, f.len()),
                Err(e) => println!("  - {} v{}: {e}", m.manifest.name, m.manifest.version),
            }
        }
    }
}
