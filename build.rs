fn main() {
    println!("cargo:rerun-if-changed=ui/mote.ico");
    println!("cargo:rerun-if-changed=mote.rc");
    embed_resource::compile("mote.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
