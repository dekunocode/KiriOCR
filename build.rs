fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=resources/app.rc");
        println!("cargo:rerun-if-changed=resources/kiriocr.ico");
        println!("cargo:rerun-if-env-changed=CARGO_FEATURE_OFFLINE");

        if std::env::var("CARGO_FEATURE_OFFLINE").is_ok() {
            let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
            let rc_src = std::fs::read_to_string("resources/app.rc")
                .expect("failed to read resources/app.rc");
            let rc_patched = rc_src
                .replace(
                    r#"VALUE "CompanyName", "deku""#,
                    r#"VALUE "CompanyName", "Local Tools""#,
                )
                .replace(
                    r#"VALUE "LegalCopyright", "Copyright (c) 2026 deku""#,
                    r#"VALUE "LegalCopyright", "MIT License""#,
                );
            let rc_dst = out_dir.join("app_offline.rc");
            std::fs::write(&rc_dst, rc_patched)
                .expect("failed to write patched offline app.rc");
            std::fs::copy("resources/kiriocr.ico", out_dir.join("kiriocr.ico"))
                .expect("failed to copy kiriocr.ico to OUT_DIR");
            embed_resource::compile(rc_dst, embed_resource::NONE)
                .manifest_optional()
                .unwrap();
        } else {
            embed_resource::compile("resources/app.rc", embed_resource::NONE)
                .manifest_optional()
                .unwrap();
        }
    }
}
