//! `build_many <dir> <write_all>`: writes `<name>.rust.txt` next to every preset.
//! Used by tools/oracle.py to compare with the original AutoIt code.
use peace_core::{apo, ini, preset};
fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("directory");
    let write_all = args.next().as_deref() == Some("1");
    for f in std::fs::read_dir(dir).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|e| e == "peace") {
            let c = preset::read(&ini::decode(&std::fs::read(&p).unwrap()), &preset::Limits::default());
            std::fs::write(p.with_extension("rust.txt"), apo::build(&c, "", write_all)).unwrap();
        }
    }
}
