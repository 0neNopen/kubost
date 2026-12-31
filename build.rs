use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/kubost.ico");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // Keep only the two small fallback DIBs in .rdata, not a second 256px icon.
    let ico = fs::read("assets/kubost.ico").unwrap();
    for size in [16_u8, 32] {
        let row = ico[6..]
            .as_chunks::<16>()
            .0
            .iter()
            .take(7)
            .find(|r| r[0] == size)
            .unwrap();
        let len = u32::from_le_bytes(row[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(row[12..16].try_into().unwrap()) as usize;
        fs::write(out.join(format!("{size}.dib")), &ico[offset..offset + len]).unwrap();
    }
    let sdk = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10"));
    let mut tools: Vec<_> = fs::read_dir(sdk.join("bin"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    tools.sort();
    let res = out.join("kubost.res");
    let script = out.join("kubost.rc");
    fs::write(&script, "101 ICON \"assets/kubost.ico\"\n").unwrap();
    for tool in std::iter::once(PathBuf::from("rc.exe")).chain(tools.into_iter().rev()) {
        if Command::new(tool)
            .args(["/nologo", "/fo"])
            .arg(&res)
            .arg(&script)
            .status()
            .is_ok_and(|s| s.success())
        {
            println!("cargo:rustc-link-arg-bin=kubost={}", res.display());
            return;
        }
    }
    println!("cargo:warning=Windows resource compiler unavailable. Using the runtime icon only.");
}
