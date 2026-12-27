fn main() {
    println!("cargo:rerun-if-changed=ui/mote.ico");
    println!("cargo:rerun-if-changed=mote.rc");
    // The icon and manifest resource only exist on Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("mote.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}