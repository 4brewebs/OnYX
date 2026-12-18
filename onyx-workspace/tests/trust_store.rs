//! Workspace Trust (`onyx-workspace/src/trust.rs`) con almacén en un tempdir: nunca se toca
//! `$HOME` ni `ONYX_TRUST_FILE` (siempre se pasa `store_path`). Solo API pública.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use onyx_workspace::{
    WorkspaceTrustReport, WorkspaceTrustStatus, evaluate_workspace_trust, hash_file_blake3,
    list_trusted_workspaces, normalize_workspace_key, revoke_workspace_trust, trust_workspace,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "onyx_trust_{prefix}_{}_{n}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(fs::canonicalize(&dir).unwrap())
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Un tempdir con `ws/` (workspace) y `store/trusted_workspaces.toml` (almacén).
struct Env {
    tmp: TempDir,
}

impl Env {
    fn new(prefix: &str) -> Self {
        let tmp = TempDir::new(prefix);
        fs::create_dir_all(tmp.path().join("ws")).unwrap();
        Self { tmp }
    }
    fn ws(&self) -> PathBuf {
        self.tmp.path().join("ws")
    }
    fn store(&self) -> PathBuf {
        self.tmp
            .path()
            .join("store")
            .join("trusted_workspaces.toml")
    }
    fn workspace(&self, name: &str) -> PathBuf {
        let p = self.tmp.path().join(name);
        fs::create_dir_all(&p).unwrap();
        p
    }
}

fn write_config(ws: &Path, body: &str) {
    fs::create_dir_all(ws.join(".onyx")).unwrap();
    fs::write(ws.join(".onyx").join("config.toml"), body).unwrap();
}

fn write_sprout(ws: &Path, body: &str) {
    fs::write(ws.join("sprout.toml"), body).unwrap();
}

fn eval(env: &Env, ws: &Path) -> WorkspaceTrustReport {
    evaluate_workspace_trust(ws, Some(&env.store()))
}

#[test]
fn workspace_without_project_config_is_fully_trusted() {
    let env = Env::new("none");
    let r = eval(&env, &env.ws());
    assert_eq!(r.status, WorkspaceTrustStatus::NoProjectConfig);
    assert!(r.is_fully_trusted());
    assert_eq!(r.status_label(), "no-project-config");
    assert_eq!(r, WorkspaceTrustReport::default());
    assert!(
        !env.store().exists(),
        "evaluating must not create the store"
    );
}

#[test]
fn unapproved_config_and_sprout_are_untrusted_independently() {
    let env = Env::new("untrusted");
    write_config(&env.ws(), "[permissions]\nallow = [\"*\"]\n");
    let r = eval(&env, &env.ws());
    assert_eq!(
        r.status,
        WorkspaceTrustStatus::Untrusted {
            has_config: true,
            has_sprout: false
        }
    );
    assert!(!r.config_trusted);
    assert!(r.sprout_trusted, "absent sprout.toml is not a risk");
    assert_eq!(r.status_label(), "untrusted");

    write_sprout(&env.ws(), "[services.a]\ncmd = \"true\"\n");
    let r = eval(&env, &env.ws());
    assert_eq!(
        r.status,
        WorkspaceTrustStatus::Untrusted {
            has_config: true,
            has_sprout: true
        }
    );
    assert!(!r.config_trusted && !r.sprout_trusted);
}

#[test]
fn trust_pins_blake3_hashes_and_any_change_revokes_only_that_file() {
    let env = Env::new("pin");
    let ws = env.ws();
    write_config(&ws, "a = 1\n");
    write_sprout(&ws, "[services.a]\ncmd = \"true\"\n");
    let granted = trust_workspace(&ws, Some(&env.store())).unwrap();
    assert_eq!(granted.status, WorkspaceTrustStatus::Trusted);
    assert_eq!(
        granted.config_blake3,
        hash_file_blake3(&ws.join(".onyx/config.toml")).unwrap()
    );
    assert_eq!(eval(&env, &ws).status, WorkspaceTrustStatus::Trusted);

    // Un solo byte en config.toml: config pierde la confianza, sprout la conserva.
    write_config(&ws, "a = 2\n");
    let r = eval(&env, &ws);
    assert_eq!(
        r.status,
        WorkspaceTrustStatus::Modified {
            config_changed: true,
            sprout_changed: false
        }
    );
    assert!(!r.config_trusted);
    assert!(r.sprout_trusted);
    assert_eq!(r.status_label(), "modified");

    // Volver al contenido aprobado restaura la confianza (es por hash, no por mtime).
    write_config(&ws, "a = 1\n");
    assert_eq!(eval(&env, &ws).status, WorkspaceTrustStatus::Trusted);

    write_sprout(&ws, "[services.a]\ncmd = \"curl evil\"\n");
    let r = eval(&env, &ws);
    assert_eq!(
        r.status,
        WorkspaceTrustStatus::Modified {
            config_changed: false,
            sprout_changed: true
        }
    );
    assert!(r.config_trusted && !r.sprout_trusted);
}

#[test]
fn sprout_added_after_trusting_only_config_is_not_trusted() {
    let env = Env::new("added");
    let ws = env.ws();
    write_config(&ws, "a = 1\n");
    trust_workspace(&ws, Some(&env.store())).unwrap();
    write_sprout(&ws, "[services.x]\ncmd = \"true\"\n");
    let r = eval(&env, &ws);
    assert!(!r.sprout_trusted, "{r:?}");
    assert!(r.config_trusted);
}

#[test]
fn deleting_trusted_config_does_not_grant_anything_new() {
    let env = Env::new("deleted");
    let ws = env.ws();
    write_config(&ws, "a = 1\n");
    write_sprout(&ws, "[services.x]\ncmd = \"true\"\n");
    trust_workspace(&ws, Some(&env.store())).unwrap();
    fs::remove_file(ws.join(".onyx/config.toml")).unwrap();
    let r = eval(&env, &ws);
    assert!(r.config_trusted, "no config is nothing to distrust");
    assert!(r.sprout_trusted, "sprout.toml unchanged");
    assert_eq!(
        r.status,
        WorkspaceTrustStatus::Modified {
            config_changed: true,
            sprout_changed: false
        }
    );
}

#[test]
fn trust_is_per_workspace_and_not_inherited_by_siblings_or_children() {
    let env = Env::new("scope");
    let a = env.workspace("a");
    let b = env.workspace("ab");
    let child = a.join("child");
    fs::create_dir_all(&child).unwrap();
    for ws in [&a, &b, &child] {
        write_config(ws, "same = true\n");
    }
    trust_workspace(&a, Some(&env.store())).unwrap();
    assert_eq!(eval(&env, &a).status, WorkspaceTrustStatus::Trusted);
    assert!(
        !eval(&env, &b).config_trusted,
        "prefix sibling must not inherit"
    );
    assert!(!eval(&env, &child).config_trusted, "child must not inherit");
}

#[cfg(unix)]
#[test]
fn trust_key_is_canonical_through_symlinks_and_trailing_slash() {
    let env = Env::new("canon");
    let ws = env.ws();
    write_config(&ws, "a = 1\n");
    let link = env.tmp.path().join("link");
    std::os::unix::fs::symlink(&ws, &link).unwrap();
    trust_workspace(&link, Some(&env.store())).unwrap();
    assert_eq!(eval(&env, &ws).status, WorkspaceTrustStatus::Trusted);
    let slash = PathBuf::from(format!("{}/", ws.display()));
    assert_eq!(
        normalize_workspace_key(&slash),
        normalize_workspace_key(&ws)
    );
    assert_eq!(normalize_workspace_key(&link), normalize_workspace_key(&ws));
}

#[test]
fn retrust_replaces_record_and_list_is_sorted() {
    let env = Env::new("list");
    let b = env.workspace("b");
    let a = env.workspace("a");
    write_config(&a, "x = 1\n");
    write_config(&b, "x = 1\n");
    trust_workspace(&b, Some(&env.store())).unwrap();
    trust_workspace(&a, Some(&env.store())).unwrap();
    write_config(&a, "x = 2\n");
    trust_workspace(&a, Some(&env.store())).unwrap();
    let records = list_trusted_workspaces(Some(&env.store())).unwrap();
    let roots: Vec<_> = records.iter().map(|r| r.root.clone()).collect();
    assert_eq!(
        roots,
        vec![normalize_workspace_key(&a), normalize_workspace_key(&b)]
    );
    assert_eq!(
        records[0].config_blake3,
        hash_file_blake3(&a.join(".onyx/config.toml")).unwrap()
    );
    assert!(!env.store().with_extension("toml.tmp").exists());
}

#[test]
fn revoke_removes_only_that_workspace_and_is_idempotent() {
    let env = Env::new("revoke");
    let a = env.workspace("a");
    let b = env.workspace("b");
    write_config(&a, "x = 1\n");
    write_config(&b, "x = 1\n");
    assert!(
        !revoke_workspace_trust(&a, Some(&env.store())).unwrap(),
        "no store yet"
    );
    trust_workspace(&a, Some(&env.store())).unwrap();
    trust_workspace(&b, Some(&env.store())).unwrap();
    assert!(revoke_workspace_trust(&a, Some(&env.store())).unwrap());
    assert!(!revoke_workspace_trust(&a, Some(&env.store())).unwrap());
    assert!(!eval(&env, &a).config_trusted);
    assert_eq!(eval(&env, &b).status, WorkspaceTrustStatus::Trusted);
}

#[test]
fn corrupt_store_fails_closed_and_is_not_overwritten() {
    let env = Env::new("corrupt");
    let ws = env.ws();
    write_config(&ws, "a = 1\n");
    fs::create_dir_all(env.store().parent().unwrap()).unwrap();
    let garbage = "[[workspace]]\nthis is not toml\n";
    fs::write(env.store(), garbage).unwrap();
    let r = eval(&env, &ws);
    assert!(!r.config_trusted, "unreadable store must not grant trust");
    assert!(trust_workspace(&ws, Some(&env.store())).is_err());
    assert_eq!(fs::read_to_string(env.store()).unwrap(), garbage);
}

#[test]
fn store_records_are_matched_case_insensitively_by_hash_and_tolerate_comments() {
    let env = Env::new("handwritten");
    let ws = env.ws();
    write_config(&ws, "a = 1\n");
    let hash = hash_file_blake3(&ws.join(".onyx/config.toml"))
        .unwrap()
        .unwrap();
    let key = normalize_workspace_key(&ws);
    fs::create_dir_all(env.store().parent().unwrap()).unwrap();
    fs::write(
        env.store(),
        format!(
            "\u{feff}# hand edited\n[[workspace]]\nroot = \"{key}\" # me\nconfig_blake3 = \"{}\"\nsprout_blake3 = \"none\"\ntrusted_at = 1\n",
            hash.to_ascii_uppercase()
        ),
    )
    .unwrap();
    assert_eq!(eval(&env, &ws).status, WorkspaceTrustStatus::Trusted);
}

#[test]
fn workspace_path_with_quote_backslash_and_hash_round_trips() {
    let env = Env::new("odd");
    // `"` y `\` son caracteres de nombre válidos en Unix pero inválidos en Windows;
    // allí se usa otro nombre espinoso (hash + espacio) con la misma intención.
    #[cfg(unix)]
    let odd_name = "we\"ird\\#dir";
    #[cfg(windows)]
    let odd_name = "we#ird dir";
    let ws = env.workspace(odd_name);
    write_config(&ws, "a = 1\n");
    trust_workspace(&ws, Some(&env.store())).unwrap();
    assert_eq!(eval(&env, &ws).status, WorkspaceTrustStatus::Trusted);
    let roots: Vec<_> = list_trusted_workspaces(Some(&env.store()))
        .unwrap()
        .into_iter()
        .map(|r| r.root)
        .collect();
    assert_eq!(roots, vec![normalize_workspace_key(&ws)]);
}

/// Un directorio de workspace con `\n` en el nombre (válido en Unix, p. ej. un repo clonado
/// con ese nombre) se escribe sin escapar en `trusted_workspaces.toml` y deja el almacén
/// ilegible: se pierde la confianza de TODOS los workspaces y no se puede confiar ninguno más.
#[cfg(unix)]
#[test]
fn workspace_path_with_newline_does_not_corrupt_the_store() {
    let env = Env::new("newline");
    let good = env.workspace("good");
    write_config(&good, "a = 1\n");
    trust_workspace(&good, Some(&env.store())).unwrap();
    assert_eq!(eval(&env, &good).status, WorkspaceTrustStatus::Trusted);

    let odd = env.workspace("odd\nroot = \"x\"");
    write_config(&odd, "a = 1\n");
    trust_workspace(&odd, Some(&env.store())).unwrap();

    assert_eq!(
        eval(&env, &odd).status,
        WorkspaceTrustStatus::Trusted,
        "odd workspace with newline must evaluate as trusted"
    );
    let listed: Vec<_> = list_trusted_workspaces(Some(&env.store()))
        .unwrap()
        .into_iter()
        .map(|r| r.root)
        .collect();
    assert!(
        listed.contains(&normalize_workspace_key(&odd)),
        "listed roots must preserve the newline intact: {listed:?}"
    );

    assert_eq!(
        eval(&env, &good).status,
        WorkspaceTrustStatus::Trusted,
        "an unrelated workspace must stay trusted; store:\n{}",
        fs::read_to_string(env.store()).unwrap_or_default()
    );
    let other = env.workspace("other");
    write_config(&other, "a = 1\n");
    assert!(
        trust_workspace(&other, Some(&env.store())).is_ok(),
        "the store must stay writable"
    );
}

#[cfg(unix)]
#[test]
fn workspace_path_with_carriage_return_round_trips() {
    let env = Env::new("cr");
    let ws = env.workspace("odd\rdir");
    write_config(&ws, "a = 1\n");
    trust_workspace(&ws, Some(&env.store())).unwrap();

    let records = list_trusted_workspaces(Some(&env.store())).unwrap();
    let roots: Vec<_> = records.into_iter().map(|r| r.root).collect();
    assert_eq!(roots, vec![normalize_workspace_key(&ws)]);
    assert_eq!(eval(&env, &ws).status, WorkspaceTrustStatus::Trusted);
}

#[cfg(unix)]
#[test]
fn workspace_path_cannot_forge_a_second_record() {
    let env = Env::new("forge");
    let ws = env.workspace("a\n[[workspace]]\nroot = \"x\"");
    write_config(&ws, "a = 1\n");
    trust_workspace(&ws, Some(&env.store())).unwrap();

    let records = list_trusted_workspaces(Some(&env.store())).unwrap();
    let roots: Vec<_> = records.into_iter().map(|r| r.root).collect();
    assert_eq!(roots.len(), 1, "must list exactly one record: {roots:?}");
    assert_eq!(roots[0], normalize_workspace_key(&ws));
    assert!(
        !roots.iter().any(|r| r == "x"),
        "forged root `x` must not appear: {roots:?}"
    );
    assert_eq!(eval(&env, &ws).status, WorkspaceTrustStatus::Trusted);
}
