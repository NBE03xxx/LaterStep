fn main() {
    #[cfg(feature = "remote-preview")]
    {
        use std::{env, process::Command};
        println!("cargo:rerun-if-changed=src/eis.c");
        let dir = env::var("OUT_DIR").unwrap();
        let flags = Command::new("pkg-config")
            .args(["--cflags", "libeis-1.0"])
            .output()
            .unwrap();
        assert!(flags.status.success(), "remote-preview requires libeis-dev");
        assert!(Command::new("cc")
            .args([
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fPIC",
                "-c",
                "src/eis.c",
                "-o"
            ])
            .arg(format!("{dir}/eis.o"))
            .args(String::from_utf8(flags.stdout).unwrap().split_whitespace())
            .status()
            .unwrap()
            .success());
        assert!(Command::new("ar")
            .args([
                "crs",
                &format!("{dir}/libprobe_eis.a"),
                &format!("{dir}/eis.o")
            ])
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-search=native={dir}");
        println!("cargo:rustc-link-lib=static=probe_eis");
        println!("cargo:rustc-link-lib=eis");
    }
}
