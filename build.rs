// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
fn main() {
    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=res/brobocopy.ico");
    println!("cargo:rerun-if-changed=res/update.ico");
    let version = env!("CARGO_PKG_VERSION");
    let macros = [
        format!("APP_VERSION={},0", version.replace('.', ",")),
        format!("APP_VERSION_TEXT=\"{version}\""),
    ];
    embed_resource::compile("res/app.rc", macros)
        .manifest_required()
        .unwrap();
}
