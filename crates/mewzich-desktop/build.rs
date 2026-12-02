fn main() {
    println!("cargo:rerun-if-changed=mewzich.rc");
    println!("cargo:rerun-if-changed=assets/mewzich.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("mewzich.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed the MewZich application icon");
    }
}
