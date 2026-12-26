//! Writes the standard packages' sources into the module: every `.pw` file
//! of `packages/pw-std` and `packages/pw-platform-web`, as `pw check` is
//! given them, so a program is checked in a browser against the same ones.

use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository");
    let mut out = String::from("pub(crate) const PACKAGES: &[(&str, &str)] = &[\n");
    for dir in ["packages/pw-std", "packages/pw-platform-web"] {
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
        let mut files: Vec<_> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "pw"))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "{dir} holds no package");
        for file in files {
            println!("cargo:rerun-if-changed={}", file.display());
            let name = file.file_name().expect("a name").to_string_lossy();
            out.push_str(&format!(
                "    ({:?}, include_str!({:?})),\n",
                format!("{dir}/{name}"),
                file.display().to_string()
            ));
        }
    }
    out.push_str("];\n");
    let to = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("packages.rs");
    std::fs::write(to, out).expect("packages.rs");
}
