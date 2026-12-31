use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj = out.join("app_res.o");
    let windres = find_windres();
    let status = Command::new(&windres)
        .args(["app.rc", "-O", "coff", "-o"])
        .arg(&obj)
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
        }
        _ => {
            println!("cargo:warning=No se pudo incrustar el icono (windres).");
        }
    }
}

fn find_windres() -> String {
    if Command::new("windres").arg("--version").output().is_ok() {
        return "windres".into();
    }
    "windres".into()
}
