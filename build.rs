use std::{fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=assets/mark.rs");
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=assets/slate.manifest");
    let manifest = std::env::current_dir()
        .unwrap()
        .join("assets/slate.manifest");
    let mut rc = format!(
        "1 24 \"{}\"\n",
        manifest.display().to_string().replace('\\', "/")
    );
    for state in 0..3 {
        let path = dir.join(format!("slate{state}.ico"));
        fs::write(&path, mark::icon(state)).unwrap();
        rc.push_str(&format!(
            "{} ICON \"{}\"\n",
            101 + state,
            path.display().to_string().replace('\\', "/")
        ));
    }
    for (id, name) in [(104, "gradle"), (105, "firefox")] {
        println!("cargo:rerun-if-changed=assets/{name}.ico");
        let path = std::env::current_dir()
            .unwrap()
            .join(format!("assets/{name}.ico"));
        rc.push_str(&format!(
            "{id} ICON \"{}\"\n",
            path.display().to_string().replace('\\', "/")
        ));
    }
    let file = dir.join("slate.rc");
    fs::write(&file, rc).unwrap();
    embed_resource::compile(file, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
#[path = "assets/mark.rs"]
mod mark;
