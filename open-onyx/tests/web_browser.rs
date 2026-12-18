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

#[test]
fn workspace_panel_unit_helpers_pass_under_csp() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };

    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests")
        .join("workspace-panel-unit.html");
    let url = file_url(&page, None).unwrap();
    let result = run_level_h(&chrome, &url)
        .expect("workspace-panel-unit.html must pass under production CSP + Trusted Types");
    assert_eq!(result["ok"], serde_json::json!(true));
    assert_eq!(result["cspViolations"], serde_json::json!([]));
    assert!(
        result["passed"].as_u64().unwrap_or(0) >= 20,
        "expected >= 20 passing assertions in workspace-panel-unit.js: {result}"
    );
}

#[cfg(unix)]
fn init_dirty_secret_repo(ws: &Path) {
    let run_git = |args: &[&str]| {
        let st = std::process::Command::new("git")
            .args(args)
            .current_dir(ws)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status()
            .expect("spawn git");
        assert!(st.success(), "git {args:?} failed with {st}");
    };
    run_git(&["init", "-q"]);
    fs::write(ws.join("notes.txt"), "hello world\n").unwrap();
    fs::create_dir_all(ws.join("open-onyx/src")).unwrap();
    fs::write(ws.join("open-onyx/src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(ws.join("open-onyx/src/ui.rs"), "pub fn ui() {}\n").unwrap();
    run_git(&[
        "add",
        "notes.txt",
        "open-onyx/src/main.rs",
        "open-onyx/src/ui.rs",
    ]);
    run_git(&["commit", "-q", "-m", "initial"]);

    let wide = "wide_token_segment_".repeat(12);
    let dirty =
        format!("hello world\napi_key = \"sk-abcdefghijklmnopqrstuvwxyz1234567890\"\n{wide}\n");
    fs::write(ws.join("notes.txt"), dirty).unwrap();
    // Staged tracked file (green)
    fs::write(
        ws.join("open-onyx/src/main.rs"),
        "fn main() { println!(\"ok\"); }\n",
    )
    .unwrap();
    run_git(&["add", "open-onyx/src/main.rs"]);
    // Unstaged tracked file (red)
    fs::write(
        ws.join("open-onyx/src/ui.rs"),
        "pub fn ui() { /* edit */ }\n",
    )
    .unwrap();
    // Untracked file in nested folder (white/neutral)
    fs::create_dir_all(ws.join("docs")).unwrap();
    fs::write(ws.join("docs/guide.md"), "# Guide\n").unwrap();
}

#[cfg(unix)]
fn login_and_reload_with_csp_probe(cdp: &mut common_browser::Cdp, url: &str, api_key: &str) {
    cdp.navigate(url).expect("initial navigate");
    let login_expr = format!(
        r#"(async () => {{
            const r = await fetch('/api/v1/auth/login', {{
                method: 'POST',
                credentials: 'same-origin',
                headers: {{ 'Content-Type': 'application/json' }},
                body: JSON.stringify({{ api_key: {key} }})
            }});
            return r.status;
        }})()"#,
        key = serde_json::to_string(api_key).unwrap()
    );
    let status = cdp.eval(&login_expr).expect("login fetch");
    assert_eq!(status, serde_json::json!(200), "login must succeed");

    cdp.call_session("Network.enable", serde_json::json!({}))
        .expect("Network.enable");
    cdp.call_session(
        "Page.addScriptToEvaluateOnNewDocument",
        serde_json::json!({
            "source": "window.__onyxCspViolations = []; window.addEventListener('securitypolicyviolation', (e) => window.__onyxCspViolations.push(e.violatedDirective || e.effectiveDirective || 'violation'));"
        }),
    )
    .expect("install CSP probe");
    cdp.navigate(url).expect("authenticated reload");
}

#[cfg(unix)]
#[test]
fn workspace_chat_block_closed_fetches_nothing_and_open_close_destroys() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };

    let srv = common_web::ServeGuard::start_with(
        "ws_chat_block_lazy",
        common_web::ServeOpts {
            prepare: Some(&init_dirty_secret_repo),
            ..Default::default()
        },
    );
    let url = format!("http://{}/", srv.addr);
    let mut cdp = common_browser::Cdp::launch(&chrome).expect("launch Chrome CDP");
    login_and_reload_with_csp_probe(&mut cdp, &url, &srv.api_key);

    // Esperar al bloque `.ws-current` creado al llegar `event: workspace` + `event: state`.
    let closed_state = cdp
        .eval(
            r#"(async () => {
                const deadline = Date.now() + 8000;
                while (Date.now() < deadline) {
                    const blk = document.querySelector('details.ws-block.ws-current');
                    if (blk) {
                        const msgs = document.getElementById('messages');
                        const classes = Array.from(msgs.children).map((c) => c.id || c.className);
                        const srStatus = (document.getElementById('sr-status') || {}).textContent || '';
                        const srAlert = (document.getElementById('sr-alert') || {}).textContent || '';
                        return {
                            found: true,
                            open: blk.open,
                            hasBody: Boolean(blk.querySelector('.ws-body')),
                            headline: (blk.querySelector('.ws-headline') || {}).textContent || '',
                            slots: classes,
                            srStatus: srStatus.trim(),
                            srAlert: srAlert.trim(),
                            csp: window.__onyxCspViolations || []
                        };
                    }
                    await new Promise((r) => setTimeout(r, 40));
                }
                return { found: false };
            })()"#,
        )
        .expect("wait for .ws-current");

    assert_eq!(
        closed_state["found"],
        serde_json::json!(true),
        "block missing: {closed_state}"
    );
    assert_eq!(
        closed_state["open"],
        serde_json::json!(false),
        "block must boot closed"
    );
    assert_eq!(
        closed_state["hasBody"],
        serde_json::json!(false),
        "closed block must have no .ws-body"
    );
    assert_eq!(
        closed_state["slots"],
        serde_json::json!(["messages-history", "ws-current-slot", "live-activity-slot"]),
        "#messages slot order must be [history, ws-current-slot, liveSlot]"
    );
    assert_eq!(
        closed_state["srStatus"],
        serde_json::json!(""),
        "workspace block arrival must not announce in #sr-status"
    );
    assert_eq!(
        closed_state["srAlert"],
        serde_json::json!(""),
        "workspace block arrival must not announce in #sr-alert"
    );
    assert_eq!(closed_state["csp"], serde_json::json!([]));

    // Mientras está cerrado, 0 peticiones a /api/v1/workspace/*
    let events = cdp.drain_events();
    let ws_requests: Vec<String> = events
        .iter()
        .filter(|ev| ev.get("method").and_then(|m| m.as_str()) == Some("Network.requestWillBeSent"))
        .filter_map(|ev| {
            ev.get("params")
                .and_then(|p| p.get("request"))
                .and_then(|r| r.get("url"))
                .and_then(|u| u.as_str())
                .map(|s| s.to_string())
        })
        .filter(|u| u.contains("/api/v1/workspace/"))
        .collect();
    assert!(
        ws_requests.is_empty(),
        "closed block must issue 0 /api/v1/workspace/* requests, saw: {ws_requests:?}"
    );

    // Abrir bloque -> abrir fila `notes.txt` -> comprobar redacción y ausencia del secreto crudo.
    let opened = cdp
        .eval(
            r#"(async () => {
                const blk = document.querySelector('details.ws-block.ws-current');
                blk.querySelector('summary').click();
                const deadline = Date.now() + 8000;
                let row = null;
                while (Date.now() < deadline) {
                    row = blk.querySelector('details.ws-file[data-path="notes.txt"]');
                    if (row) break;
                    await new Promise((r) => setTimeout(r, 40));
                }
                if (!row) return { stage: 'no_row' };
                row.querySelector('summary').click();
                while (Date.now() < deadline) {
                    if (row.querySelector('.ws-diff')) break;
                    await new Promise((r) => setTimeout(r, 40));
                }
                const banner = row.querySelector('.ws-redacted-banner');
                const redacted = row.querySelector('.ws-redacted');
                const fullText = document.body.textContent || '';
                const fullHtml = document.documentElement.outerHTML || '';
                const headlineAfterOpen = (blk.querySelector('.ws-headline') || {}).textContent || '';
                return {
                    stage: 'diff_loaded',
                    hasDiff: Boolean(row.querySelector('.ws-diff')),
                    headlineAfterOpen,
                    bannerText: banner ? banner.textContent : '',
                    redactedAria: redacted ? redacted.getAttribute('aria-label') : '',
                    rawSecretInText: fullText.includes('sk-abcdefghijklmnopqrstuvwxyz1234567890'),
                    rawSecretInHtml: fullHtml.includes('sk-abcdefghijklmnopqrstuvwxyz1234567890'),
                    csp: window.__onyxCspViolations || []
                };
            })()"#,
        )
        .expect("open block and file diff");

    assert_eq!(
        opened["stage"],
        serde_json::json!("diff_loaded"),
        "{opened}"
    );
    assert_eq!(opened["hasDiff"], serde_json::json!(true), "{opened}");
    let hl_open = opened["headlineAfterOpen"].as_str().unwrap_or("");
    assert!(
        !hl_open.contains("NaN") && hl_open.contains("4 files changed") && !hl_open.contains("(+0"),
        "headline after opening status must show real counts without NaN: {hl_open:?}"
    );
    assert!(
        opened["bannerText"]
            .as_str()
            .unwrap_or("")
            .contains("Secrets redacted in this view"),
        "missing redaction banner: {opened}"
    );
    assert_eq!(
        opened["redactedAria"],
        serde_json::json!("redacted"),
        "{opened}"
    );
    assert_eq!(
        opened["rawSecretInText"],
        serde_json::json!(false),
        "raw secret leaked in text!"
    );
    assert_eq!(
        opened["rawSecretInHtml"],
        serde_json::json!(false),
        "raw secret leaked in HTML!"
    );
    assert_eq!(opened["csp"], serde_json::json!([]));

    // Cerrar bloque -> destruye `.ws-body` y `.ws-diff` del DOM al dispararse `toggle`.
    let closed_after = cdp
        .eval(
            r#"(async () => {
                const blk = document.querySelector('details.ws-block.ws-current');
                const toggled = new Promise((resolve) =>
                    blk.addEventListener('toggle', () => resolve(), { once: true })
                );
                blk.querySelector('summary').click();
                await toggled;
                return {
                    open: blk.open,
                    hasBody: Boolean(blk.querySelector('.ws-body')),
                    hasDiff: Boolean(blk.querySelector('.ws-diff')),
                    csp: window.__onyxCspViolations || []
                };
            })()"#,
        )
        .expect("close block");
    assert_eq!(closed_after["open"], serde_json::json!(false));
    assert_eq!(closed_after["hasBody"], serde_json::json!(false));
    assert_eq!(closed_after["hasDiff"], serde_json::json!(false));
    assert_eq!(closed_after["csp"], serde_json::json!([]));

    // Abrir sidebar desktop y panel lateral `#panel-workspace` -> árbol Tracked/Untracked con carpetas + colores Git + modal inspector.
    let side_check = cdp
        .eval(
            r#"(async () => {
                const panelsBtn = document.getElementById('panels-btn');
                const panel = document.getElementById('panel-workspace');
                const badge = document.getElementById('workspace-badge');
                const dlg = document.getElementById('ws-diff-dialog');
                const badgeBefore = badge ? badge.textContent : '';
                panelsBtn.click();
                panel.querySelector('summary').click();
                const deadline = Date.now() + 8000;
                let rowBtn = null;
                while (Date.now() < deadline) {
                    rowBtn = panel.querySelector('button.ws-side-row[data-path="notes.txt"]');
                    if (rowBtn) break;
                    await new Promise((r) => setTimeout(r, 40));
                }
                if (!rowBtn) return { stage: 'no_side_row', badgeBefore };
                const rowRect = rowBtn.getBoundingClientRect();
                const hasTrackedGroup = Boolean(panel.querySelector('details.ws-tree-group[data-group="tracked"]'));
                const hasUntrackedGroup = Boolean(panel.querySelector('details.ws-tree-group[data-group="untracked"]'));
                const srcDir = panel.querySelector('details.ws-tree-dir[data-dir="open-onyx/src"]');
                const hasFolderBox = Boolean(srcDir && srcDir.querySelector('.ws-folder-box'));
                const mainBtn = panel.querySelector('button.ws-side-row[data-path="open-onyx/src/main.rs"]');
                const uiBtn = panel.querySelector('button.ws-side-row[data-path="open-onyx/src/ui.rs"]');
                const guideBtn = panel.querySelector('button.ws-side-row[data-path="docs/guide.md"]');
                const mainLeafName = mainBtn ? (mainBtn.querySelector('.ws-side-name') || {}).textContent : '';
                const mainIsGreen = Boolean(mainBtn && mainBtn.classList.contains('ws-git--added'));
                const uiIsRed = Boolean(uiBtn && uiBtn.classList.contains('ws-git--unstaged'));
                const guideIsWhite = Boolean(guideBtn && guideBtn.classList.contains('ws-git--untracked'));

                rowBtn.click();
                while (Date.now() < deadline) {
                    if (dlg.open && dlg.querySelector('.ws-diff')) break;
                    await new Promise((r) => setTimeout(r, 40));
                }
                const dlgOpen = dlg.open;
                const dlgHasDiff = Boolean(dlg.querySelector('.ws-diff'));
                const dlgBanner = (dlg.querySelector('.ws-redacted-banner') || {}).textContent || '';
                const dlgRedactedAria = (dlg.querySelector('.ws-redacted') || { getAttribute: () => '' }).getAttribute('aria-label');
                const dlgTitle = (document.getElementById('ws-diff-dialog-title') || {}).textContent || '';
                const dlgRawSecret = (dlg.textContent || '').includes('sk-abcdefghijklmnopqrstuvwxyz1234567890');
                const dlgClosed = new Promise((resolve) =>
                    dlg.addEventListener('close', () => resolve(), { once: true })
                );
                document.getElementById('ws-diff-dialog-close').click();
                await dlgClosed;
                const dlgOpenAfterClose = dlg.open;
                const dlgBodyEmptyAfterClose = (document.getElementById('ws-diff-dialog-body') || {}).childNodes.length === 0;

                const toggled = new Promise((resolve) =>
                    panel.addEventListener('toggle', () => resolve(), { once: true })
                );
                panel.querySelector('summary').click();
                await toggled;
                return {
                    stage: 'done',
                    badgeBefore,
                    rowHeight: rowRect.height,
                    hasTrackedGroup,
                    hasUntrackedGroup,
                    hasSrcDir: Boolean(srcDir),
                    hasFolderBox,
                    mainLeafName,
                    mainIsGreen,
                    uiIsRed,
                    guideIsWhite,
                    dlgOpen,
                    dlgHasDiff,
                    dlgBanner,
                    dlgRedactedAria,
                    dlgTitle,
                    dlgRawSecret,
                    dlgOpenAfterClose,
                    dlgBodyEmptyAfterClose,
                    openAfterClose: panel.open,
                    hasBodyAfterClose: Boolean(panel.querySelector('.ws-body')),
                    csp: window.__onyxCspViolations || []
                };
            })()"#,
        )
        .expect("check ADE sidebar workspace tree + modal inspector");
    assert_eq!(
        side_check["stage"],
        serde_json::json!("done"),
        "{side_check}"
    );
    assert!(
        side_check["badgeBefore"]
            .as_str()
            .unwrap_or("")
            .contains("4 files"),
        "sidebar badge must reflect dirty file count: {side_check}"
    );
    assert!(
        side_check["rowHeight"].as_f64().unwrap_or(999.0) <= 52.0,
        "sidebar row must stay compact on a single line: {side_check}"
    );
    assert_eq!(
        side_check["hasTrackedGroup"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["hasUntrackedGroup"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["hasSrcDir"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["hasFolderBox"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["mainLeafName"],
        serde_json::json!("main.rs"),
        "{side_check}"
    );
    assert_eq!(
        side_check["mainIsGreen"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["uiIsRed"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["guideIsWhite"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["dlgOpen"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert_eq!(
        side_check["dlgHasDiff"],
        serde_json::json!(true),
        "{side_check}"
    );
    assert!(
        side_check["dlgBanner"]
            .as_str()
            .unwrap_or("")
            .contains("Secrets redacted in this view"),
        "modal inspector missing redaction banner: {side_check}"
    );
    assert_eq!(side_check["dlgRedactedAria"], serde_json::json!("redacted"));
    assert_eq!(side_check["dlgTitle"], serde_json::json!("notes.txt"));
    assert_eq!(side_check["dlgRawSecret"], serde_json::json!(false));
    assert_eq!(side_check["dlgOpenAfterClose"], serde_json::json!(false));
    assert_eq!(
        side_check["dlgBodyEmptyAfterClose"],
        serde_json::json!(true)
    );
    assert_eq!(side_check["openAfterClose"], serde_json::json!(false));
    assert_eq!(side_check["hasBodyAfterClose"], serde_json::json!(false));
    assert_eq!(side_check["csp"], serde_json::json!([]));
}

#[cfg(unix)]
#[test]
fn workspace_chat_block_mobile_360x740_layout_and_targets() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };

    let srv = common_web::ServeGuard::start_with(
        "ws_chat_block_mobile",
        common_web::ServeOpts {
            prepare: Some(&init_dirty_secret_repo),
            ..Default::default()
        },
    );
    let url = format!("http://{}/", srv.addr);
    let mut cdp = common_browser::Cdp::launch(&chrome).expect("launch Chrome CDP");
    cdp.call_session(
        "Emulation.setDeviceMetricsOverride",
        serde_json::json!({
            "width": 360,
            "height": 740,
            "deviceScaleFactor": 3,
            "mobile": true
        }),
    )
    .expect("set mobile 360x740 viewport");
    login_and_reload_with_csp_probe(&mut cdp, &url, &srv.api_key);

    let metrics = cdp
        .eval(
            r#"(async () => {
                const deadline = Date.now() + 8000;
                let blk = null;
                while (Date.now() < deadline) {
                    blk = document.querySelector('details.ws-block.ws-current');
                    if (blk) break;
                    await new Promise((r) => setTimeout(r, 40));
                }
                if (!blk) return { ok: false, reason: 'no_block' };
                blk.querySelector('summary').click();
                let row = null;
                while (Date.now() < deadline) {
                    row = blk.querySelector('details.ws-file[data-path="notes.txt"]');
                    if (row) break;
                    await new Promise((r) => setTimeout(r, 40));
                }
                if (!row) return { ok: false, reason: 'no_row' };
                row.querySelector('summary').click();
                let diff = null;
                while (Date.now() < deadline) {
                    diff = row.querySelector('.ws-diff');
                    if (diff) break;
                    await new Promise((r) => setTimeout(r, 40));
                }
                if (!diff) return { ok: false, reason: 'no_diff' };

                const blkSum = blk.querySelector('summary').getBoundingClientRect();
                const refreshBtn = blk.querySelector('.ws-refresh-btn').getBoundingClientRect();
                const rowSum = row.querySelector('summary').getBoundingClientRect();
                return {
                    ok: true,
                    docScrollW: document.documentElement.scrollWidth,
                    winInnerW: window.innerWidth,
                    blkSumW: blkSum.width,
                    blkSumH: blkSum.height,
                    refreshW: refreshBtn.width,
                    refreshH: refreshBtn.height,
                    rowSumW: rowSum.width,
                    rowSumH: rowSum.height,
                    diffScrollW: diff.scrollWidth,
                    diffClientW: diff.clientWidth,
                    csp: window.__onyxCspViolations || []
                };
            })()"#,
        )
        .expect("evaluate mobile layout metrics");

    assert_eq!(metrics["ok"], serde_json::json!(true), "{metrics}");
    let doc_w = metrics["docScrollW"].as_f64().unwrap();
    let win_w = metrics["winInnerW"].as_f64().unwrap();
    assert!(
        doc_w <= win_w,
        "page overflowed horizontally at 360px: scrollWidth={doc_w} > innerWidth={win_w}; {metrics}"
    );
    assert!(
        metrics["blkSumH"].as_f64().unwrap() >= 44.0
            && metrics["blkSumW"].as_f64().unwrap() >= 44.0,
        "block <summary> below 44x44 target: {metrics}"
    );
    assert!(
        metrics["refreshH"].as_f64().unwrap() >= 44.0
            && metrics["refreshW"].as_f64().unwrap() >= 44.0,
        "Refresh button below 44x44 target: {metrics}"
    );
    assert!(
        metrics["rowSumH"].as_f64().unwrap() >= 44.0
            && metrics["rowSumW"].as_f64().unwrap() >= 44.0,
        "file row <summary> below 44x44 target: {metrics}"
    );
    assert!(
        metrics["diffScrollW"].as_f64().unwrap() > metrics["diffClientW"].as_f64().unwrap(),
        "wide diff line must scroll inside .ws-diff: {metrics}"
    );
    assert_eq!(metrics["csp"], serde_json::json!([]));
}

#[test]
fn front_test_fixtures_and_scenarios_match_contract() {
    let tests_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests");
    let fixtures_dir = tests_dir.join("fixtures");
    let scenarios_dir = tests_dir.join("scenarios");

    for name in [
        "F1.json",
        "F2.json",
        "F3.json",
        "F-classic.json",
        "hostile.json",
    ] {
        let p = fixtures_dir.join(name);
        assert!(p.is_file(), "missing fixture {}", p.display());
    }

    let f2: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(fixtures_dir.join("F2.json")).unwrap()).unwrap();
    let f2_nodes = f2["nodes"].as_array().unwrap();
    assert_eq!(f2_nodes.len(), 500, "F2 must have 500 concepts");
    let f2_agents = f2_nodes.iter().filter(|n| n["kind"] == "agent").count();
    assert_eq!(f2_agents, 2, "F2 must have 2 agents");

    let f3: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(fixtures_dir.join("F3.json")).unwrap()).unwrap();
    let f3_nodes = f3["nodes"].as_array().unwrap();
    assert_eq!(f3_nodes.len(), 2000, "F3 must have 2000 concepts");
    let f3_ticks: std::collections::BTreeSet<u64> = f3_nodes
        .iter()
        .filter_map(|n| n["mem_tick"].as_u64())
        .collect();
    assert!(
        f3_ticks.len() > 600,
        "F3 must span > 600 anchor columns, got {}",
        f3_ticks.len()
    );

    let hostile_raw = fs::read_to_string(fixtures_dir.join("hostile.json")).unwrap();
    let hostile: serde_json::Value = serde_json::from_str(&hostile_raw).unwrap();
    let has_hostile = hostile["nodes"].as_array().unwrap().iter().any(|n| {
        n["label"]
            .as_str()
            .is_some_and(|s| s.contains("<img") && s.contains('\u{202E}') && s.contains('\u{0007}'))
    });
    assert!(
        has_hostile,
        "hostile.json must include <img, U+202E, and \\u0007"
    );

    for sc in [
        "S1.json", "S2.json", "S3.json", "S4.json", "S5.json", "S-G.json",
    ] {
        let p = scenarios_dir.join(sc);
        assert!(p.is_file(), "missing scenario {}", p.display());
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert!(v["turns"].is_array(), "{sc} must declare turns");
        assert!(v["expected"].is_object(), "{sc} must declare expected");
    }

    let checks_js = fs::read_to_string(tests_dir.join("checks.js")).unwrap();
    for sink in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
        "eval(",
        "new Function",
    ] {
        assert!(!checks_js.contains(sink), "checks.js must not use `{sink}`");
    }
    let readme = fs::read_to_string(tests_dir.join("README.md")).unwrap();
    for profile in [
        "1440",
        "360",
        "forced-colors",
        "prefers-reduced-motion",
        "protanopia",
        "achromatopsia",
    ] {
        assert!(
            readme.contains(profile),
            "web/tests/README.md missing profile `{profile}`"
        );
    }
}

#[test]
fn level_h_ui_state_storage_contract() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };
    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests")
        .join("ui-state.html");
    let url = file_url(&page, None).unwrap();
    let result = run_level_h(&chrome, &url).expect("ui-state.html level H page must pass");
    assert_eq!(result["ok"], serde_json::json!(true), "{result}");
    assert_eq!(result["cspViolations"], serde_json::json!(0), "{result}");
}

#[test]
fn level_h_graph_layout_model_unit_tests() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };
    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests")
        .join("graph-layout.html");
    let url = file_url(&page, None).unwrap();
    let result = run_level_h(&chrome, &url).expect("graph-layout.html level H page must pass");
    assert_eq!(result["ok"], serde_json::json!(true), "{result}");
    assert_eq!(result["f2Concepts"], serde_json::json!(500), "{result}");
    assert!(
        result["f3Columns"].as_u64().unwrap_or(0) > 600,
        "expected > 600 columns on F3: {result}"
    );
    assert_eq!(result["cspViolations"], serde_json::json!(0), "{result}");
}

#[test]
fn level_h_graph_wave3_views_and_inspector() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };
    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests")
        .join("graph-wave3.html");
    let url = file_url(&page, None).unwrap();
    let result = run_level_h(&chrome, &url).expect("graph-wave3.html level H page must pass");
    assert_eq!(result["ok"], serde_json::json!(true), "{result}");
    assert_eq!(result["cspViolations"], serde_json::json!(0), "{result}");
}

#[test]
fn level_h_graph_wave4_zoom_classic_switcher_sse_budget() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };
    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests")
        .join("graph-wave4.html");
    let url = file_url(&page, None).unwrap();
    let result = run_level_h(&chrome, &url).expect("graph-wave4.html level H page must pass");
    assert_eq!(result["ok"], serde_json::json!(true), "{result}");
    assert_eq!(result["cspViolations"], serde_json::json!(0), "{result}");
    let f3_dom = result["f3DomCount"].as_u64().unwrap_or(u64::MAX);
    assert!(f3_dom <= 2500, "F3 DOM count exceeded 2500: {result}");
    let f3_cols = result["f3ColCount"].as_u64().unwrap_or(0);
    assert!(f3_cols > 600, "F3 column count must be > 600: {result}");
}

#[test]
fn graph_wave4_static_spec_invariants() {
    let web_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    let graph_js = fs::read_to_string(web_dir.join("graph.js")).unwrap();
    assert!(
        !graph_js.contains("setInterval"),
        "graph.js must not contain setInterval anywhere"
    );

    let classic_js = fs::read_to_string(web_dir.join("graph-classic.js")).unwrap();
    for sym in ["layoutDesktop", "layoutMobile", "drawCard", "edgeGeometry"] {
        assert!(
            classic_js.contains(sym),
            "graph-classic.js must define `{sym}`"
        );
    }

    let graph_css = fs::read_to_string(web_dir.join("graph.css")).unwrap();
    for rule in [".gb-svg", ".gb-edge", ".gb-card", ".gb-zoom-hud", "--col-w"] {
        assert!(graph_css.contains(rule), "graph.css must contain `{rule}`");
    }
}

#[test]
fn level_h_chat_pwa_ux_and_visual_polish() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };
    let page = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("web")
        .join("tests")
        .join("pwa-ux.html");
    let url = file_url(&page, None).unwrap();
    let result = run_level_h(&chrome, &url).expect("pwa-ux.html level H page must pass");
    assert_eq!(result["ok"], serde_json::json!(true), "{result}");
    assert_eq!(result["cspViolations"], serde_json::json!(0), "{result}");
}

#[test]
fn chat_pwa_ux_static_spec_invariants() {
    let web_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    let index_html = fs::read_to_string(web_dir.join("index.html")).unwrap();
    let app_js = fs::read_to_string(web_dir.join("app.js")).unwrap();
    let styles_css = fs::read_to_string(web_dir.join("styles.css")).unwrap();
    let graph_css = fs::read_to_string(web_dir.join("graph.css")).unwrap();

    // update-chat-watchdog-timeout: zero setInterval in app.js
    assert!(
        !app_js.contains("setInterval"),
        "app.js must not use setInterval"
    );

    // add-announce-queue: closed live-region allowlist in index.html
    for tag in index_html.split('<').skip(1) {
        let Some((open_tag, _)) = tag.split_once('>') else {
            continue;
        };
        let is_live = open_tag.contains("aria-live=")
            || open_tag.contains("role=\"status\"")
            || open_tag.contains("role=\"alert\"")
            || open_tag.contains("role=\"log\"");
        if is_live {
            let allowed = open_tag.contains("id=\"sr-status\"")
                || open_tag.contains("id=\"sr-alert\"")
                || open_tag.contains("data-sr")
                || open_tag.contains("id=\"login-error\"")
                || open_tag.contains("id=\"edit-mem-error\"")
                || open_tag.contains("id=\"llm-modal-status\"");
            assert!(
                allowed,
                "unexpected live region in index.html: <{open_tag}>"
            );
        }
    }

    // add-topbar-conditional-chips + add-session-popover + add-chat-actions-menu + add-mobile-panels-drawer
    let chips_start = index_html.find("class=\"topbar-chips\"").unwrap();
    let chips_end = index_html.find("class=\"topbar-actions\"").unwrap();
    let chips_slice = &index_html[chips_start..chips_end];
    for id in [
        "id=\"trust-pill\"",
        "id=\"freeze-chip\"",
        "id=\"ctx-chip\"",
        "id=\"stop-btn\"",
    ] {
        assert!(chips_slice.contains(id), "topbar-chips must contain `{id}`");
    }
    assert!(
        !index_html.contains("role=\"tablist\""),
        "index.html must not contain mobile tablist"
    );
    assert!(
        index_html.contains("id=\"panels-drawer\""),
        "index.html must contain #panels-drawer"
    );

    // polish-pwa-visual-design invariants in styles.css and graph.css
    for rule in ["@starting-style", "allow-discrete", "tabular-nums", "52rem"] {
        assert!(
            styles_css.contains(rule),
            "styles.css must contain `{rule}`"
        );
    }
    for rule in [
        "@starting-style",
        "allow-discrete",
        "radial-gradient",
        "color-mix",
        "tabular-nums",
    ] {
        assert!(graph_css.contains(rule), "graph.css must contain `{rule}`");
    }
}

#[cfg(unix)]
#[test]
fn ui_state_storage_persists_sidebar_and_panels_on_e_and_m() {
    let Some(chrome) = require_chrome_or_skip() else {
        return;
    };

    let srv = common_web::ServeGuard::start("ui_state_persist");
    let url = format!("http://{}/", srv.addr);
    let mut cdp = common_browser::Cdp::launch(&chrome).expect("launch Chrome CDP");

    // Profile E (1440x900)
    cdp.call_session(
        "Emulation.setDeviceMetricsOverride",
        serde_json::json!({ "width": 1440, "height": 900, "deviceScaleFactor": 1, "mobile": false }),
    )
    .unwrap();
    login_and_reload_with_csp_probe(&mut cdp, &url, &srv.api_key);

    let step1 = cdp
        .eval(
            r#"(async () => {
                localStorage.removeItem('onyx.ui.v1');
                return { beforeKey: localStorage.getItem('onyx.ui.v1') };
            })()"#,
        )
        .unwrap();
    assert!(step1["beforeKey"].is_null());

    // Reload with empty key, seed valid graphView + unknown key, then toggle sidebar + Plan.
    cdp.navigate(&url).unwrap();
    let step2 = cdp
        .eval(
            r#"(async () => {
                const shell = document.getElementById('workspace-shell');
                const initiallyClosed = shell && shell.dataset.sidebar === 'closed';
                localStorage.setItem('onyx.ui.v1', JSON.stringify({
                    v: 1, sidebar: false, panels: { plan: false }, graphView: 'classic', 'x-test': 1
                }));
                document.getElementById('panels-btn').click();
                const plan = document.querySelector('details[data-panel="plan"]');
                if (plan) plan.querySelector('summary').click();
                await new Promise((r) => setTimeout(r, 80));
                const saved = JSON.parse(localStorage.getItem('onyx.ui.v1') || 'null');
                return { initiallyClosed, saved, csp: window.__onyxCspViolations || [] };
            })()"#,
        )
        .unwrap();
    assert_eq!(step2["initiallyClosed"], serde_json::json!(true), "{step2}");
    assert_eq!(step2["saved"]["v"], serde_json::json!(1), "{step2}");
    assert_eq!(
        step2["saved"]["sidebar"],
        serde_json::json!(true),
        "{step2}"
    );
    assert_eq!(
        step2["saved"]["panels"]["plan"],
        serde_json::json!(true),
        "{step2}"
    );
    assert_eq!(
        step2["saved"]["graphView"],
        serde_json::json!("classic"),
        "{step2}"
    );
    assert_eq!(step2["saved"]["x-test"], serde_json::json!(1), "{step2}");
    assert_eq!(step2["csp"], serde_json::json!([]));

    // Reload -> Plan and sidebar stay open; then corrupt key and reload -> defaults restored.
    cdp.navigate(&url).unwrap();
    let step3 = cdp
        .eval(
            r#"(async () => {
                const shell = document.getElementById('workspace-shell');
                const plan = document.querySelector('details[data-panel="plan"]');
                const keptOpen = Boolean(shell && shell.dataset.sidebar === 'open' && plan && plan.open);
                localStorage.setItem('onyx.ui.v1', '{');
                return { keptOpen };
            })()"#,
        )
        .unwrap();
    assert_eq!(step3["keptOpen"], serde_json::json!(true), "{step3}");

    cdp.navigate(&url).unwrap();
    let step4 = cdp
        .eval(
            r#"(async () => {
                const shell = document.getElementById('workspace-shell');
                const plan = document.querySelector('details[data-panel="plan"]');
                const recoveredClosed = Boolean(shell && shell.dataset.sidebar === 'closed' && plan && !plan.open);
                document.getElementById('panels-btn').click();
                await new Promise((r) => setTimeout(r, 60));
                const rewritten = JSON.parse(localStorage.getItem('onyx.ui.v1') || 'null');
                return { recoveredClosed, rewritten };
            })()"#,
        )
        .unwrap();
    assert_eq!(step4["recoveredClosed"], serde_json::json!(true), "{step4}");
    assert_eq!(step4["rewritten"]["v"], serde_json::json!(1), "{step4}");
    assert_eq!(
        step4["rewritten"]["sidebar"],
        serde_json::json!(true),
        "{step4}"
    );
}
