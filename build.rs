use std::{env, fs, path::PathBuf, process::Command};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for name in ["VelaDock.ico", "VelaDock.manifest"] {
        println!("cargo:rerun-if-changed=packaging/{name}");
        fs::copy(format!("packaging/{name}"), dir.join(name))?;
    }
    let version = env!("CARGO_PKG_VERSION");
    let number = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    fs::write(
        dir.join("app.rc"),
        format!(
            r#"
1 ICON "VelaDock.ico"
1 24 "VelaDock.manifest"
1 VERSIONINFO
FILEVERSION {number}
PRODUCTVERSION {number}
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Nezeronxer\0"
      VALUE "FileDescription", "VelaDock\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "veladock\0"
      VALUE "OriginalFilename", "VelaDock.exe\0"
      VALUE "ProductName", "VelaDock\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
        ),
    )?;
    let (mut command, resource) = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin=veladock=/MANIFEST:NO");
        let mut command = Command::new("rc.exe");
        command.args(["/nologo", "/foapp.res", "app.rc"]);
        (command, "app.res")
    } else {
        let compiler = if cfg!(windows) {
            "windres".to_owned()
        } else {
            let arch = env::var("TARGET").unwrap();
            format!("{}-w64-mingw32-windres", arch.split('-').next().unwrap())
        };
        let mut command = Command::new(compiler);
        command.args(["-i", "app.rc", "-O", "coff", "-o", "app.o"]);
        (command, "app.o")
    };
    assert!(
        command.current_dir(&dir).status()?.success(),
        "Windows resource build failed"
    );
    println!(
        "cargo:rustc-link-arg-bin=veladock={}",
        dir.join(resource).display()
    );
    Ok(())
}
