// Decode the tree atlas on the build host and keep just the class portraits
// from the large multi-image background sheets.
use std::{env, fs, path::PathBuf};
fn main() {
    let version = env::var("DEP_POBDATA_TREE_VERSION").unwrap();
    let root = PathBuf::from(format!("../../src/TreeData/{version}"));
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", root.display());
    let atlas = image::open(root.join("skills.webp")).unwrap().into_rgba8();
    let mut code = format!(
        "const ATLAS:[usize;2]=[{},{}];\nfn portrait(class:&str)->&'static [u8]{{match class{{\n",
        atlas.width(),
        atlas.height()
    );
    fs::write(out.join("atlas"), atlas.as_raw()).unwrap();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        if let Some(class) = name.strip_prefix("background-") {
            let img = image::open(&path)
                .unwrap()
                .crop_imm(0, 0, 1500, 1500)
                .thumbnail(512, 512);
            fs::write(out.join(name), img.into_rgba8().as_raw()).unwrap();
            code.push_str(&format!("{class:?}=>include_bytes!({name:?}),\n"));
        }
    }
    code.push_str("_=>panic!(\"missing class artwork: {class}\"),}}");
    fs::write(out.join("sprites.rs"), code).unwrap();
}
