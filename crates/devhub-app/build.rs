fn main() {
    println!("cargo:rerun-if-changed=newenv.rc");
    println!("cargo:rerun-if-changed=../../assets/newenv.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("newenv.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed NewEnv icon");
    }
}
