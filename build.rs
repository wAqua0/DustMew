use std::{fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=assets/mark.rs");
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=assets/slate.manifest");
    let (arch, filename) = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "x86_64" => ("amd64", "DustMew.exe"),
        "aarch64" => ("arm64", "DustMew.arm64.exe"),
        other => panic!("Unsupported Windows architecture: {other}"),
    };
    let manifest = dir.join("DustMew.manifest");
    fs::write(
        &manifest,
        include_str!("assets/slate.manifest").replace("amd64", arch),
    )
    .unwrap();
    let mut rc = format!(
        "1 24 \"{}\"\n",
        manifest.display().to_string().replace('\\', "/")
    );
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    rc.push_str(&format!(
        r#"1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904E4"
        BEGIN
            VALUE "FileDescription", "DustMew - Windows tray cleaner\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "OriginalFilename", "{filename}\0"
            VALUE "ProductName", "DustMew\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1252
    END
END
"#
    ));
    for (base, white) in [(101, false), (106, true)] {
        for state in 0..3 {
            let id = base + state;
            let path = dir.join(format!("dustmew{id}.ico"));
            fs::write(&path, mark::icon(state, white)).unwrap();
            rc.push_str(&format!(
                "{id} ICON \"{}\"\n",
                path.display().to_string().replace('\\', "/")
            ));
        }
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
    let file = dir.join("dustmew.rc");
    fs::write(&file, rc).unwrap();
    embed_resource::compile(file, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
#[path = "assets/mark.rs"]
mod mark;
