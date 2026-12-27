//! أدوات البناء. كلها Rust، فما في إشي زيادة للتثبيت:
//!   cargo xtask ui          بيبني الواجهة بـ target/ui
//!   cargo xtask build       الواجهة، بعدها البرنامج: target/release/oncore-check.exe
//!   cargo xtask check       بيتأكد إن الملف بيشتغل على ويندوز نضيف (بدون مكتبات زيادة)
//!   cargo xtask shot <dir>  بيصوّر البرنامج وهو شغال، وبيفشل إذا الواجهة فيها أخطاء. بعده أسماء صفحات: هي بس
mod shot;

use std::{env, error::Error, fs, path::Path, process::Command};

pub type Res<T = ()> = Result<T, Box<dyn Error>>;

const EXE: &str = "target/release/oncore-check.exe";

fn main() -> Res {
    env::set_current_dir(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or("root")?,
    )?;
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["ui"] => ui(),
        ["build"] => ui()
            .and_then(|_| cargo(&["build", "--release", "-p", "oncore-check"]))
            .and_then(|_| check()),
        ["check"] => check(),
        ["shot", dir, ref only @ ..] => shot::run(Path::new(dir), only),
        _ => Err("cargo xtask <ui | build | check | shot DIR [PAGE...]>".into()),
    }
}

fn cargo(args: &[&str]) -> Res {
    let ok = Command::new(env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(args)
        .status()?
        .success();
    ok.then_some(())
        .ok_or_else(|| format!("cargo {} failed", args.join(" ")).into())
}

fn ui() -> Res {
    cargo(&[
        "build",
        "--release",
        "-p",
        "oncore-ui",
        "--target",
        "wasm32-unknown-unknown",
    ])?;
    let out = Path::new("target/ui");
    if out.exists() {
        fs::remove_dir_all(out)?;
    }
    copy_dir(Path::new("ui/assets"), out)?;
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path("target/wasm32-unknown-unknown/release/oncore_ui.wasm")
        .web(true)?
        .typescript(false)
        .generate(out)?;
    fs::write(
        out.join("boot.js"),
        "import init from './oncore_ui.js';\ninit({ module_or_path: './oncore_ui_bg.wasm' });\n",
    )?;
    // خطوط الهوية ترخيصها ما بيسمح برفعها، فبتنجاب من مجلد محلي. بدونها الخط Segoe UI
    if let Some(dir) = env::var_os("ONCORE_FONTS") {
        for f in fs::read_dir(dir)? {
            let f = f?.path();
            if f.extension().is_some_and(|e| e == "woff2") {
                fs::copy(&f, out.join("fonts").join(f.file_name().ok_or("name")?))?;
            }
        }
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Res {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else {
            fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

/// ويندوز النضيف ما عليه Visual C++ Redistributable
fn check() -> Res {
    let exe = fs::read(EXE)?;
    for dll in ["VCRUNTIME140", "MSVCP140", "WebView2Loader.dll"] {
        let needle: Vec<u8> = dll.bytes().collect();
        if exe
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(&needle))
        {
            return Err(format!("{EXE} بيحتاج {dll}، وما بيشتغل على جهاز نضيف").into());
        }
    }
    println!(
        "OK {EXE}: {:.1} MB، بدون مكتبات زيادة",
        exe.len() as f64 / 1e6
    );
    Ok(())
}
