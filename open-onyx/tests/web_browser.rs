//! Tests de navegador con Chrome headless (`add-front-browser-tests-chrome`, D-12).

mod common_browser;
#[cfg(unix)]
mod common_web;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use common_browser::{
    file_url, find_chrome_in, require_chrome_or_skip, resolve_chrome_or_skip, run_level_h,
};

fn make_fake_exe(dir: &Path, name: &str) -> PathBuf {
    #[cfg(windows)]
    let file_name = format!("{name}.exe");
    #[cfg(not(windows))]
    let file_name = name.to_string();

    let path = dir.join(file_name);
    fs::write(&path, b"#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).unwrap();
    }
    path
}

fn extract_csp_header_from_web_rs() -> String {
    let src = include_str!("../src/web.rs");
    let needle = "const CSP_HEADER: &str = \"";
    let start = src
        .find(needle)
        .expect("CSP_HEADER constant not found in open-onyx/src/web.rs")
        + needle.len();
    let rest = &src[start..];
    let end = rest
        .find("\";")
        .expect("unterminated CSP_HEADER literal in open-onyx/src/web.rs");
    rest[..end].to_string()
}

fn extract_meta_csp(html: &str) -> Option<String> {
    let needle = r#"http-equiv="Content-Security-Policy""#;
    let pos = html.find(needle)?;
    let rest = &html[pos + needle.len()..];
    let content_key = r#"content=""#;
    let cpos = rest.find(content_key)? + content_key.len();
    let val = &rest[cpos..];
    let end = val.find('"')?;
    Some(val[..end].to_string())
}

#[test]
fn find_chrome_prefers_onyx_chrome_env() {
    let tmp = std::env::temp_dir().join(format!("onyx_browser_find_env_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let path_chrome = make_fake_exe(&tmp, "google-chrome");
    let fake_path = std::env::join_paths([tmp.as_path()]).unwrap();

    // Sin ONYX_CHROME elige el ejecutable en PATH.
    let from_path = find_chrome_in(None, Some(fake_path.as_os_str()), &[]);
    assert_eq!(from_path.as_deref(), Some(path_chrome.as_path()));

    // Con ONYX_CHROME explícito gana sobre PATH.
    let explicit = OsStr::new("/opt/chrome/chrome");
    let chosen = find_chrome_in(Some(explicit), Some(fake_path.as_os_str()), &[]);
    assert_eq!(chosen, Some(PathBuf::from("/opt/chrome/chrome")));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn missing_chrome_skips_unless_required() {
    let empty_dir =
        std::env::temp_dir().join(format!("onyx_browser_missing_{}", std::process::id()));
    let _ = fs::remove_dir_all(&empty_dir);
    fs::create_dir_all(&empty_dir).unwrap();
    let empty_path = std::env::join_paths([empty_dir.as_path()]).unwrap();

    let found = find_chrome_in(None, Some(empty_path.as_os_str()), &[]);
    assert!(found.is_none(), "empty fake PATH must find no Chrome");

    // Sin ONYX_REQUIRE_CHROME=1 omite (Ok(None)).
    let skipped = resolve_chrome_or_skip(None, false).expect("must skip when not required");
    assert!(skipped.is_none());

    // Con ONYX_REQUIRE_CHROME=1 falla nombrando el navegador ausente.
    let err = resolve_chrome_or_skip(None, true).expect_err("must fail when required");
    assert!(
        err.to_ascii_lowercase().contains("chrome"),
        "error must name missing browser: {err}"
    );

    let _ = fs::remove_dir_all(&empty_dir);
}

#[test]
fn csp_meta_in_test_pages_matches_header() {
    let expected = extract_csp_header_from_web_rs();
    let tests_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests");
    let entries: Vec<_> = fs::read_dir(&tests_dir)
        .expect("open-onyx/web/tests directory must exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(OsStr::to_str) == Some("html"))
        .collect();
    assert!(
        !entries.is_empty(),
        "expected at least one HTML test page in {}",
        tests_dir.display()
    );

    for page in entries {
        let html = fs::read_to_string(&page).unwrap();
        let meta = extract_meta_csp(&html).unwrap_or_else(|| {
            panic!(
                "{} is missing <meta http-equiv=\"Content-Security-Policy\" content=\"...\">",
                page.display()
            )
        });
        assert_eq!(
            meta,
            expected,
            "CSP meta in {} drifted from CSP_HEADER in open-onyx/src/web.rs",
            page.display()
        );
    }

    // Ningún archivo de web/tests/ se incrusta en el binario.
    let web_rs = include_str!("../src/web.rs");
    assert!(
        !web_rs.contains("web/tests/"),
        "open-onyx/web/tests/ must never be embedded into web.rs"
    );
}

#[test]
fn level_h_page_reports_result_and_csp_blocks_sinks() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };

    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests")
        .join("harness-smoke.html");

    // 1. Página sana bajo la CSP de producción: ok=true, 0 violaciones.
    let ok_url = file_url(&page, None).unwrap();
    let result = run_level_h(&chrome, &ok_url).expect("healthy level H smoke page must pass");
    assert_eq!(result["ok"], serde_json::json!(true));
    assert_eq!(result["safeDom"], serde_json::json!(true));
    assert_eq!(result["cspViolations"], serde_json::json!([]));

    // 2. Asignación a innerHTML: Trusted Types bloquea el sink y el arnés falla.
    let sink_url = file_url(&page, Some("sink=innerHTML")).unwrap();
    let err = run_level_h(&chrome, &sink_url)
        .expect_err("level H page assigning innerHTML must fail under Trusted Types");
    assert!(
        err.contains("TrustedHTML") || err.contains("require-trusted-types-for"),
        "failure must report Trusted Types violation: {err}"
    );
}

#[cfg(unix)]
#[test]
fn cdp_hello_roundtrip() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };

    let srv = common_web::ServeGuard::start("cdp_hello");
    let url = format!("http://{}/", srv.addr);
    let user_data_dir = {
        let mut cdp = common_browser::Cdp::launch_at(&chrome, &url)
            .expect("launch Chrome CDP against ServeGuard");
        let dir = cdp.user_data_dir().to_path_buf();
        let val = cdp.eval("1 + 1").expect("evaluate 1 + 1 over CDP");
        assert_eq!(val, serde_json::json!(2));
        dir
    };

    // Verificar con deadline (sin sleep fijo) que no queda ningún proceso Chrome con ese user-data-dir.
    let pattern = format!("user-data-dir={}", user_data_dir.display());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match std::process::Command::new("pgrep")
            .args(["-f", &pattern])
            .output()
        {
            Ok(out) if !out.status.success() => break,
            Ok(out) => {
                if std::time::Instant::now() >= deadline {
                    panic!(
                        "leftover Chrome process after Cdp::drop for {pattern}: {}",
                        String::from_utf8_lossy(&out.stdout)
                    );
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => break,
        }
    }
}
