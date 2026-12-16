//! End-to-end tests for the `viri` binary against real gardens.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::os::unix::fs::PermissionsExt;

use assert_cmd::cargo::cargo_bin_cmd;
use camino::Utf8PathBuf;
use jj_lib::config::ConfigLayer;
use jj_lib::config::ConfigSource;
use jj_lib::config::StackedConfig;
use jj_lib::ref_name::WorkspaceNameBuf;
use jj_lib::settings::UserSettings;
use jj_lib::workspace::Workspace;
use tempfile::TempDir;

thread_local! {
    /// The XDG state directory for the test on this thread, so kept
    /// buffers never land in the real one. Even when tests share a thread,
    /// each garden's buffers have a directory of their own.
    static STATE_HOME: TempDir = TempDir::new().unwrap();
}

fn state_home() -> Utf8PathBuf {
    STATE_HOME.with(|dir| Utf8PathBuf::try_from(dir.path().to_owned()).unwrap())
}

/// Where viri keeps failed saves' buffers for the garden at `root`.
fn kept_dir(root: &Utf8PathBuf) -> Utf8PathBuf {
    let root = root.canonicalize_utf8().unwrap();
    let encoded = root
        .as_str()
        .trim_start_matches('/')
        .replace('%', "%25")
        .replace('/', "%2F");
    state_home().join("viri").join("recovery").join(encoded)
}

/// The binary, kept away from the real viri config and state.
fn cmd() -> assert_cmd::Command {
    let mut cmd = cargo_bin_cmd!("viri");
    cmd.env("XDG_CONFIG_HOME", "/nonexistent-viri-config");
    cmd.env("XDG_STATE_HOME", state_home());
    // miette's graphical reports wrap at a width that temp-dir paths can
    // push a message across, splitting the text tests match on.
    cmd.env("NO_GRAPHICS", "1");
    cmd
}

/// A garden named `name` in a fresh jj workspace, its `viri.kdl` holding
/// `nodes` and no bodies.
fn bare_garden(name: &str, nodes: &[String]) -> (TempDir, Utf8PathBuf) {
    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().canonicalize().unwrap()).unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        Workspace::init_simple(&settings(), dir.path(), &WorkspaceNameBuf::from("default"))
            .await
            .unwrap();
    });
    fs_err::write(
        root.join("viri.kdl"),
        format!("garden \"{name}\"\n\n{}", nodes.join("\n")),
    )
    .unwrap();
    (dir, root)
}

fn node(id: &str, slug: &str) -> String {
    format!("node \"{id}\" {{\n    slug \"{slug}\"\n    created \"2026-11-21T10:00:00Z\"\n}}\n")
}

/// The `other` garden: a second `harissa` and a `pantry`.
fn other_garden() -> (TempDir, Utf8PathBuf) {
    bare_garden(
        "other",
        &[node("xkkkkkkk", "harissa"), node("lmnoprst", "pantry")],
    )
}

/// The binary with a viri config listing `roots`, followed by `extra`.
fn configured(roots: &[&Utf8PathBuf], extra: &str) -> (TempDir, assert_cmd::Command) {
    let dir = TempDir::new().unwrap();
    let viri = dir.path().join("viri");
    fs_err::create_dir(&viri).unwrap();
    let gardens: String = roots
        .iter()
        .map(|root| format!("garden \"{root}\"\n"))
        .collect();
    fs_err::write(viri.join("config.kdl"), format!("{gardens}{extra}")).unwrap();
    let mut cmd = cmd();
    cmd.env("XDG_CONFIG_HOME", dir.path());
    (dir, cmd)
}

#[test]
fn ls_spans_every_garden_and_qualifies_shared_slugs() {
    let (_a, test) = garden();
    let (_b, other) = other_garden();
    let (dir, mut viri) = configured(&[&test, &other], "");
    viri.args(["ls"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(concat!(
            "q  viridian\n",
            "z  test/harissa  #recipe #spicy\n",
            "x  other/harissa\n",
            "l  pantry\n",
        ));
}

#[test]
fn the_garden_flag_narrows_a_read_to_one_garden() {
    let (_a, test) = garden();
    let (_b, other) = other_garden();
    let (dir, mut viri) = configured(&[&test, &other], "");
    viri.args(["ls", "--garden", "other"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout("x  harissa\nl  pantry\n");
}

#[test]
fn show_and_edit_find_the_garden_holding_the_node() {
    let (_a, test) = garden();
    let (_b, other) = other_garden();
    let (dir, mut viri) = configured(&[&test, &other], "");
    viri.args(["show", "x"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(predicates::str::contains(
            "id \"xkkkkkkk\"\nslug \"harissa\"\n",
        ));

    let (dir, mut viri) = configured(&[&test, &other], "");
    viri.args(["edit", "x"])
        .current_dir(dir.path())
        .env("VISUAL", body_editor(&dir, "Toast the cumin."))
        .assert()
        .success();
    let body = fs_err::read_to_string(other.join("xkkkkkkk harissa.viri")).unwrap();
    assert_eq!(body, "Toast the cumin.\n");
    assert!(!test.join("xkkkkkkk harissa.viri").exists());
}

#[test]
fn a_prefix_matching_nodes_in_two_gardens_is_ambiguous() {
    let (_a, test) = garden();
    let (_b, other) = bare_garden("other", &[node("zxxxxxxx", "zest")]);
    let (dir, mut viri) = configured(&[&test, &other], "");
    viri.args(["show", "z"])
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicates::str::contains("matches several node ids"));
}

#[test]
fn a_node_id_in_two_gardens_fails() {
    let (_a, test) = garden();
    let (_b, other) = bare_garden("other", &[node("zkqpmzxy", "copy")]);
    let (dir, mut viri) = configured(&[&test, &other], "");
    viri.args(["ls"])
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicates::str::contains("node zkqpmzxy is in two gardens"));
}

#[test]
fn an_unreachable_configured_garden_fails_reads() {
    let missing = Utf8PathBuf::from("/nonexistent-viri-garden");
    let (dir, mut viri) = configured(&[&missing], "");
    viri.args(["ls"])
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicates::str::contains("can't reach the garden"));
}

#[test]
fn the_enclosing_garden_appears_once_when_configured_too() {
    let (_a, test) = garden();
    let (_dir, mut viri) = configured(&[&test], "");
    viri.args(["ls"])
        .current_dir(&test)
        .assert()
        .success()
        .stdout("q  viridian\nz  harissa  #recipe #spicy\n");
}

#[test]
fn new_prefers_the_enclosing_garden_over_the_default() {
    let (_a, test) = garden();
    let (_b, other) = other_garden();
    let (dir, mut viri) = configured(&[&test, &other], "default \"other\"\n");
    viri.args(["new"])
        .current_dir(&test)
        .env("VISUAL", slug_editor(&dir, "sesame-noodles"))
        .assert()
        .success();
    let meta = fs_err::read_to_string(test.join("viri.kdl")).unwrap();
    assert!(meta.contains("slug \"sesame-noodles\""), "{meta}");
}

/// Runs `viri new` outside any garden with the `other` garden, plus `test` when `both`, and
/// `extra`, then returns what happened and the `other` garden's metadata.
fn new_outside(extra: &str, args: &[&str], both: bool) -> (assert_cmd::assert::Assert, String) {
    let (_a, test) = garden();
    let (_b, other) = other_garden();
    let roots: Vec<&Utf8PathBuf> = if both {
        vec![&test, &other]
    } else {
        vec![&other]
    };
    let (dir, mut viri) = configured(&roots, extra);
    let assert = viri
        .arg("new")
        .args(args)
        .current_dir(dir.path())
        .env("VISUAL", slug_editor(&dir, "sesame-noodles"))
        .assert();
    let meta = fs_err::read_to_string(other.join("viri.kdl")).unwrap();
    (assert, meta)
}

#[test]
fn new_uses_the_default_outside_any_garden() {
    let (assert, meta) = new_outside("default \"other\"\n", &[], true);
    assert.success();
    assert!(meta.contains("slug \"sesame-noodles\""), "{meta}");
}

#[test]
fn new_uses_a_named_garden() {
    let (assert, meta) = new_outside("", &["-g", "other"], true);
    assert.success();
    assert!(meta.contains("slug \"sesame-noodles\""), "{meta}");
}

#[test]
fn new_uses_the_only_known_garden() {
    let (assert, meta) = new_outside("", &[], false);
    assert.success();
    assert!(meta.contains("slug \"sesame-noodles\""), "{meta}");
}

#[test]
fn new_asks_which_garden_when_several_could_take_it() {
    let (assert, meta) = new_outside("", &[], true);
    assert.failure().stderr(predicates::str::contains(
        "which garden should the new node go in",
    ));
    assert!(!meta.contains("sesame-noodles"), "{meta}");
}

#[test]
fn new_outside_any_garden_with_no_config_fails() {
    let dir = TempDir::new().unwrap();
    cmd()
        .args(["new"])
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicates::str::contains("no garden found"));
}

#[test]
fn an_unknown_garden_name_lists_the_known_ones() {
    let (_b, other) = other_garden();
    let (dir, mut viri) = configured(&[&other], "");
    viri.args(["ls", "-g", "work"])
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicates::str::contains("no garden is named `work`"))
        .stderr(predicates::str::contains("named other"));
}

#[test]
fn an_unknown_default_fails() {
    let (assert, _meta) = new_outside("default \"work\"\n", &[], true);
    assert
        .failure()
        .stderr(predicates::str::contains("no garden is named `work`"));
}

#[test]
fn a_broken_config_fails_every_command() {
    let (_a, test) = garden();
    let (dir, mut viri) = configured(&[], "garden \"relative\"\n");
    viri.args(["ls"])
        .arg("--garden")
        .arg(&test)
        .current_dir(dir.path())
        .assert()
        .failure()
        .stderr(predicates::str::contains("is relative"));
}

#[test]
fn an_unreadable_config_fails_naming_it_once() {
    let config_home = TempDir::new().unwrap();
    // A directory where the config file should be.
    let config = config_home.path().join("viri").join("config.kdl");
    fs_err::create_dir_all(&config).unwrap();
    let stderr = failure_stderr(
        cmd()
            .args(["ls"])
            .env("XDG_CONFIG_HOME", config_home.path()),
    );
    assert_eq!(
        stderr.matches(config.to_str().unwrap()).count(),
        1,
        "{stderr}"
    );
}

#[test]
fn the_config_falls_back_to_home() {
    let (_garden_dir, root) = garden();
    let home = TempDir::new().unwrap();
    let config = home.path().join(".config").join("viri");
    fs_err::create_dir_all(&config).unwrap();
    // Exercises `~/` expansion against $HOME, too.
    let name = root.file_name().unwrap();
    fs_err::rename(&root, home.path().join(name)).unwrap();
    fs_err::write(config.join("config.kdl"), format!("garden \"~/{name}\"\n")).unwrap();
    cmd()
        .args(["ls"])
        .current_dir(home.path())
        .env_remove("XDG_CONFIG_HOME")
        .env("HOME", home.path())
        .assert()
        .success()
        .stdout(predicates::str::contains("harissa"));
}

/// Runs `cmd`, which must fail, and returns its stderr.
fn failure_stderr(cmd: &mut assert_cmd::Command) -> String {
    let output = cmd.output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

/// Asserts `stderr` leads with `headline` and names `path` exactly once.
fn names_once(stderr: &str, headline: &str, path: &str) {
    assert!(stderr.contains(headline), "{stderr}");
    assert_eq!(stderr.matches(path).count(), 1, "{stderr}");
}

#[test]
fn a_non_utf8_xdg_config_home_fails() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = TempDir::new().unwrap();
    let stderr = failure_stderr(
        cmd()
            .args(["ls"])
            .current_dir(dir.path())
            .env("XDG_CONFIG_HOME", std::ffi::OsStr::from_bytes(b"/bad-\xff")),
    );
    names_once(
        &stderr,
        "can't use the viri config's path",
        "/bad-\u{fffd}/viri/config.kdl",
    );
}

#[test]
fn a_deleted_working_directory_says_so() {
    let dir = TempDir::new().unwrap();
    let gone = dir.path().join("gone");
    fs_err::create_dir(&gone).unwrap();
    // Delete the directory from inside it, then run viri there.
    let output = std::process::Command::new("sh")
        .args(["-c", "cd \"$1\" && rmdir \"$1\" && exec \"$2\" ls", "sh"])
        .arg(&gone)
        .arg(env!("CARGO_BIN_EXE_viri"))
        .env("XDG_CONFIG_HOME", "/nonexistent-viri-config")
        .env("XDG_STATE_HOME", state_home())
        .env("NO_GRAPHICS", "1")
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("can't read the working directory"),
        "{stderr}"
    );
    assert!(!stderr.contains("no garden found"), "{stderr}");
}

#[test]
fn a_garden_value_with_a_slash_is_a_path() {
    let (_garden_dir, root) = garden();
    let parent = root.parent().unwrap();
    let name = root.file_name().unwrap();
    cmd()
        .args(["ls", "--garden", &format!("./{name}")])
        .current_dir(parent)
        .assert()
        .success()
        .stdout(predicates::str::contains("harissa"));
    cmd()
        .args(["ls", "--garden", "."])
        .current_dir(&root)
        .assert()
        .success();
}

/// `cmd` with miette's graphical reports, as a terminal gets them: the
/// narratable ones `cmd()` asks for leave out a wrapped diagnostic's own
/// related errors.
fn graphical(cmd: &mut assert_cmd::Command) -> &mut assert_cmd::Command {
    cmd.env_remove("NO_GRAPHICS").env("NO_COLOR", "1")
}

/// A node in `viri.kdl` with no slug.
fn slugless_node(id: &str) -> String {
    format!("node \"{id}\" {{\n    created \"2026-11-21T10:00:00Z\"\n}}\n")
}

#[test]
fn an_invalid_node_in_viri_kdl_says_what_is_wrong() {
    let (_dir, root) = bare_garden("broken", &[slugless_node("zkqpmzxy")]);
    let stderr = failure_stderr(cmd().args(["ls", "--garden"]).arg(&root));
    assert!(stderr.contains("node zkqpmzxy is invalid"), "{stderr}");
    assert!(stderr.contains("slug (line 3): required"), "{stderr}");
}

#[test]
fn an_invalid_named_garden_says_what_is_wrong() {
    let (_dir, root) = bare_garden("broken", &[slugless_node("zkqpmzxy")]);
    let (_config, mut cmd) = configured(&[&root], "");
    let stderr = failure_stderr(graphical(&mut cmd).args(["ls", "--garden", "broken"]));
    assert!(
        stderr.contains("no readable garden is named `broken`"),
        "{stderr}"
    );
    assert!(stderr.contains("slug (line 3): required"), "{stderr}");
}

#[test]
fn a_viri_kdl_syntax_error_says_where() {
    let (_dir, root) = bare_garden("broken", &[]);
    fs_err::write(root.join("viri.kdl"), "garden \"broken\"\nnode \"zkqp\n").unwrap();
    let stderr = failure_stderr(graphical(&mut cmd()).args(["ls", "--garden"]).arg(&root));
    assert!(stderr.contains("failed to parse"), "{stderr}");
    // kdl's own diagnostic, not just its one-line summary.
    assert!(
        stderr.contains("Unexpected newline in single-line quoted string"),
        "{stderr}"
    );
}

#[test]
fn a_duplicate_body_keeps_its_help() {
    let (_dir, root) = garden();
    fs_err::write(root.join("zkqpmzxy stale.viri"), "old").unwrap();
    let stderr = failure_stderr(cmd().args(["show", "zk", "--garden"]).arg(&root));
    assert!(stderr.contains("has several body files"), "{stderr}");
    assert!(stderr.contains("remove the stale one"), "{stderr}");
}

fn settings() -> std::sync::Arc<UserSettings> {
    let mut config = StackedConfig::with_defaults();
    let mut user = ConfigLayer::empty(ConfigSource::User);
    user.set_value("user.name", "Test").unwrap();
    user.set_value("user.email", "test@example.com").unwrap();
    user.set_value("operation.hostname", "test").unwrap();
    user.set_value("operation.username", "test").unwrap();
    config.add_layer(user);
    std::sync::Arc::new(UserSettings::from_config_and_home_dir(config, None).unwrap())
}

/// A garden with one node (`harissa`, tagged `recipe`, parented on the
/// design note) and a body.
fn garden() -> (TempDir, Utf8PathBuf) {
    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        Workspace::init_simple(&settings(), dir.path(), &WorkspaceNameBuf::from("default"))
            .await
            .unwrap();
    });

    fs_err::write(
        root.join("viri.kdl"),
        concat!(
            "garden \"test\"\n",
            "\n",
            "node \"qmplyuym\" {\n",
            "    slug \"viridian\"\n",
            "    created \"2026-11-20T14:46:41Z\"\n",
            "}\n",
            "\n",
            "node \"zkqpmzxy\" {\n",
            "    slug \"harissa\"\n",
            "    created \"2026-11-21T10:00:00Z\"\n",
            "    tags \"recipe\" \"spicy\"\n",
            "    parents \"qmplyuym\"\n",
            "}\n",
        ),
    )
    .unwrap();

    // Seed the body the way viri itself does: committed below @.
    let id: viri_core::NodeId = "zkqpmzxy".parse().unwrap();
    let bodies = runtime.block_on(async {
        let mut bodies = viri_core::body::Bodies::open_with(settings(), &root)
            .await
            .unwrap();
        bodies
            .write_body(&id, None, "harissa", Some("Blend the chilis.\n"), "new")
            .await
            .unwrap();
        bodies
    });
    drop(bodies);
    (dir, root)
}

/// An "editor" that fills the empty `slug ""` line with a real slug.
fn slug_editor(dir: &TempDir, slug: &str) -> Utf8PathBuf {
    let path = dir.path().join("fill-slug.sh");
    fs_err::write(
        &path,
        format!("#!/bin/sh\nsed -i.bak 's/^slug \"\"$/slug \"{slug}\"/' \"$1\" && rm \"$1.bak\"\n"),
    )
    .unwrap();
    let mut perms = fs_err::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    fs_err::set_permissions(&path, perms).unwrap();
    Utf8PathBuf::try_from(path).unwrap()
}

/// An "editor" that appends a line to the body.
fn body_editor(dir: &TempDir, line: &str) -> Utf8PathBuf {
    let path = dir.path().join("edit-body.sh");
    fs_err::write(
        &path,
        format!("#!/bin/sh\nprintf '%s\\n' '{line}' >> \"$1\"\n"),
    )
    .unwrap();
    let mut perms = fs_err::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    fs_err::set_permissions(&path, perms).unwrap();
    Utf8PathBuf::try_from(path).unwrap()
}

#[test]
fn ls_lists_short_ids_slugs_and_tags() {
    let (_dir, root) = garden();
    cmd()
        .args(["ls"])
        .arg("--garden")
        .arg(&root)
        .assert()
        .success()
        .stdout("q  viridian\nz  harissa  #recipe #spicy\n");
}

#[test]
fn show_prints_the_edit_buffer() {
    let (_dir, root) = garden();
    cmd()
        .args(["show", "z"])
        .arg("--garden")
        .arg(&root)
        .assert()
        .success()
        .stdout(concat!(
            "---\n",
            "id \"zkqpmzxy\"\n",
            "slug \"harissa\"\n",
            "created \"2026-11-21T10:00:00Z\"\n",
            "tags \"recipe\" \"spicy\"\n",
            "parents \"qmplyuym\"\n",
            "---\n",
            "Blend the chilis.\n",
        ));
}

#[test]
fn show_prints_only_the_frontmatter_for_a_bodiless_node() {
    let (_dir, root) = garden();
    cmd()
        .args(["show", "q"])
        .arg("--garden")
        .arg(&root)
        .assert()
        .success()
        .stdout("---\nid \"qmplyuym\"\nslug \"viridian\"\ncreated \"2026-11-20T14:46:41Z\"\n---\n");
}

#[test]
fn new_without_a_body_creates_no_body_file() {
    let (dir, root) = garden();
    cmd()
        .args(["new", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", slug_editor(&dir, "sesame-noodles"))
        .assert()
        .success();

    let meta = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    assert!(meta.contains("slug \"sesame-noodles\""), "{meta}");
    assert!(!root.join("sesame-noodles.viri").exists());
    let bodies = fs_err::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains("sesame"))
        .count();
    assert_eq!(bodies, 0);
}

#[test]
fn new_creates_a_node_with_body_and_metadata() {
    let (dir, root) = garden();
    let editor = script(
        &dir,
        "slug-and-body.sh",
        "#!/bin/sh\nsed -i.bak 's/^slug \"\"$/slug sesame-noodles/' \"$1\" && rm \"$1.bak\"\nprintf 'Boil.\\n' >> \"$1\"\n",
    );
    cmd()
        .args(["new", "z"])
        .arg("--garden")
        .arg(&root)
        .env("EDITOR", &editor)
        .env("VISUAL", &editor)
        .assert()
        .success();

    let meta = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    assert!(meta.contains("slug \"sesame-noodles\""), "{meta}");
    assert!(meta.contains("parents \"zkqpmzxy\""), "{meta}");
    let bodies: Vec<_> = fs_err::read_dir(&root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("sesame") || name.contains("sesame"))
        .collect();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
}

#[test]
fn new_without_a_slug_keeps_a_recovery_file_and_changes_nothing() {
    let (dir, root) = garden();
    let meta_before = fs_err::read_to_string(root.join("viri.kdl")).unwrap();

    let no_op = dir.path().join("noop.sh");
    fs_err::write(&no_op, "#!/bin/sh\nexit 0\n").unwrap();
    let mut perms = fs_err::metadata(&no_op).unwrap().permissions();
    perms.set_mode(0o755);
    fs_err::set_permissions(&no_op, perms).unwrap();

    cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &no_op)
        .assert()
        .failure()
        .stderr(predicates::str::contains("recovery"));

    let meta_after = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    assert_eq!(meta_before, meta_after);
    assert_eq!(fs_err::read_dir(kept_dir(&root)).unwrap().count(), 1);
    // The buffer is kept outside the garden, so the garden gains nothing.
    assert!(!root.join(".viri").exists());
    assert!(!root.join(".gitignore").exists());
}

#[test]
fn edit_renames_a_stale_slug() {
    let (dir, root) = garden();
    let rename = dir.path().join("rename.sh");
    fs_err::write(
        &rename,
        "#!/bin/sh\nsed -i.bak 's/^slug \"harissa\"$/slug \"harissa-paste\"/' \"$1\" && rm \"$1.bak\"\n",
    )
    .unwrap();
    let mut perms = fs_err::metadata(&rename).unwrap().permissions();
    perms.set_mode(0o755);
    fs_err::set_permissions(&rename, perms).unwrap();

    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &rename)
        .assert()
        .success();

    assert!(root.join("zkqpmzxy harissa-paste.viri").is_file());
    assert!(!root.join("zkqpmzxy harissa.viri").exists());
    let meta = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    assert!(meta.contains("slug \"harissa-paste\""), "{meta}");
}

#[test]
fn edit_appends_to_the_body() {
    let (dir, root) = garden();
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", body_editor(&dir, "Toast the cumin."))
        .assert()
        .success();

    let body = fs_err::read_to_string(root.join("zkqpmzxy harissa.viri")).unwrap();
    assert!(body.contains("Blend the chilis."));
    assert!(body.contains("Toast the cumin."));
}

#[test]
fn show_reports_an_unknown_prefix() {
    let (_dir, root) = garden();
    cmd()
        .args(["show", "w"])
        .arg("--garden")
        .arg(&root)
        .assert()
        .failure()
        .stderr(predicates::str::contains("no node id starts with `w`"));
}

#[test]
fn show_rejects_a_malformed_prefix() {
    let (_dir, root) = garden();
    cmd()
        .args(["show", "ZK"])
        .arg("--garden")
        .arg(&root)
        .assert()
        .code(2)
        .stderr(predicates::str::contains("invalid value 'ZK'"))
        .stderr(predicates::str::contains("invalid node id prefix"));
}

/// An "editor" that quits without touching the buffer.
fn noop_editor(dir: &TempDir) -> Utf8PathBuf {
    script(dir, "noop.sh", "#!/bin/sh\nexit 0\n")
}

fn script(dir: &TempDir, name: &str, body: &str) -> Utf8PathBuf {
    let path = dir.path().join(name);
    fs_err::write(&path, body).unwrap();
    let mut perms = fs_err::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    fs_err::set_permissions(&path, perms).unwrap();
    Utf8PathBuf::try_from(path).unwrap()
}

#[test]
fn edit_with_an_untouched_valid_buffer_is_a_noop() {
    let (dir, root) = garden();
    let meta_before = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", noop_editor(&dir))
        .assert()
        .success();
    assert_eq!(
        fs_err::read_to_string(root.join("viri.kdl")).unwrap(),
        meta_before
    );
}

#[test]
fn edit_uses_editor_when_visual_is_unset() {
    let (dir, root) = garden();
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env_remove("VISUAL")
        .env("EDITOR", noop_editor(&dir))
        .assert()
        .success();
}

#[test]
fn a_missing_editor_program_fails_loudly() {
    let (_dir, root) = garden();
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", "/nonexistent-viri-editor")
        .assert()
        .failure()
        .stderr(predicates::str::contains("failed to start the editor"));
}

/// The garden's one kept buffer: its node id and its text.
fn kept(root: &Utf8PathBuf) -> (String, String) {
    let entries: Vec<_> = fs_err::read_dir(kept_dir(root))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let [entry] = entries.as_slice() else {
        panic!("expected one kept buffer, found {}", entries.len());
    };
    let name = entry.file_name().into_string().unwrap();
    let id = name.strip_suffix(".viri").unwrap().to_owned();
    (id, fs_err::read_to_string(entry.path()).unwrap())
}

/// `viri recover <prefix>` in the garden at `root`, with `editor`.
fn recover(root: &Utf8PathBuf, prefix: &str, editor: &Utf8PathBuf) -> assert_cmd::assert::Assert {
    cmd()
        .args(["recover", prefix])
        .arg("--garden")
        .arg(root)
        .env("VISUAL", editor)
        .assert()
}

#[test]
fn recover_saves_a_kept_new_node_and_removes_its_buffer() {
    let (dir, root) = garden();
    let break_slug = script(
        &dir,
        "break.sh",
        "#!/bin/sh\nsed -i.bak 's/^slug \"\"$/slug \"unterminated/' \"$1\" && rm \"$1.bak\"\n",
    );
    cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &break_slug)
        .assert()
        .failure()
        .stderr(predicates::str::contains("viri recover"));
    let (id, text) = kept(&root);
    assert!(text.contains("// viri: (buffer) (line "), "{text}");

    let fix = script(
        &dir,
        "fix.sh",
        "#!/bin/sh\nsed -i.bak 's/^slug \"unterminated$/slug \"recovered\"/' \"$1\" && rm \"$1.bak\"\n",
    );
    recover(&root, &id[..4], &fix)
        .success()
        .stdout(predicates::str::ends_with("recovered\n"));
    let meta = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    assert!(
        meta.contains(&format!("node \"{id}\" {{\n    slug \"recovered\"")),
        "{meta}"
    );
    assert_eq!(fs_err::read_dir(kept_dir(&root)).unwrap().count(), 0);
}

#[test]
fn recover_without_a_kept_buffer_fails() {
    let (dir, root) = garden();
    recover(&root, "z", &noop_editor(&dir))
        .failure()
        .stderr(predicates::str::contains("no kept buffer"));
}

#[test]
fn recover_resolves_prefixes_among_kept_buffers_only() {
    let (dir, root) = garden();
    let recovery = kept_dir(&root);
    fs_err::create_dir_all(&recovery).unwrap();
    // Files not named `<id>.viri` aren't kept buffers.
    fs_err::write(recovery.join("notes.txt"), "").unwrap();
    fs_err::write(recovery.join("zkkkkkkk.viri"), "").unwrap();
    fs_err::write(recovery.join("zkkkkkkl.viri"), "").unwrap();
    recover(&root, "zk", &noop_editor(&dir))
        .failure()
        .stderr(predicates::str::contains("matches several node ids"));
    // `n` would match nothing, notes.txt included.
    recover(&root, "n", &noop_editor(&dir))
        .failure()
        .stderr(predicates::str::contains("no kept buffer"));
}

#[test]
fn unreadable_recovery_files_fail_recover() {
    let (dir, root) = garden();
    let recovery = kept_dir(&root);
    fs_err::create_dir_all(&recovery).unwrap();
    // A directory where a kept buffer's file should be can't be read.
    fs_err::create_dir(recovery.join("zkkkkkkk.viri")).unwrap();
    recover(&root, "zk", &noop_editor(&dir))
        .failure()
        .stderr(predicates::str::contains("can't use the kept buffers"));

    fs_err::remove_dir_all(&recovery).unwrap();
    fs_err::write(&recovery, "a file, not a directory").unwrap();
    recover(&root, "zk", &noop_editor(&dir))
        .failure()
        .stderr(predicates::str::contains("can't use the kept buffers"));
}

#[test]
fn quitting_with_parse_errors_keeps_a_recovery_file() {
    let (dir, root) = garden();
    let editor = script(
        &dir,
        "break-only.sh",
        "#!/bin/sh\nsed -i.bak 's/^slug \"\"$/slug \"broken line/' \"$1\" && rm \"$1.bak\"\n",
    );
    cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &editor)
        .assert()
        .failure()
        .stderr(predicates::str::contains("recovery"));
    let recovery = kept_dir(&root);
    let saved_entry = fs_err::read_dir(&recovery)
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let saved_path = Utf8PathBuf::try_from(saved_entry.path()).unwrap();
    let saved = fs_err::read_to_string(&saved_path).unwrap();
    assert!(saved.contains("broken line"), "{saved}");
}

#[test]
fn an_invalid_buffer_runs_the_editor_once() {
    let (dir, root) = garden();
    // Appends to the body every time it runs, never fixing the slug.
    let editor = script(
        &dir,
        "append.sh",
        "#!/bin/sh\necho >> \"$(dirname \"$0\")/rounds\"\necho 'more body' >> \"$1\"\n",
    );
    cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &editor)
        .assert()
        .failure()
        // Line 5 of the kept buffer, below the two comments viri adds.
        .stderr(predicates::str::contains("slug (line 5): required"));
    let rounds = fs_err::read_to_string(dir.path().join("rounds")).unwrap();
    assert_eq!(rounds.lines().count(), 1);
    kept(&root);
}

#[test]
fn a_recovery_failure_reports_the_lost_buffer() {
    let (dir, root) = garden();
    // A file where viri's state directory should be.
    let state_home = dir.path().join("state");
    fs_err::create_dir(&state_home).unwrap();
    fs_err::write(state_home.join("viri"), "a file, not a directory").unwrap();
    // The body line is the user's work; the error must hand it back.
    cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", body_editor(&dir, "words worth keeping"))
        .env("XDG_STATE_HOME", &state_home)
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "could not write the recovery file",
        ))
        .stderr(predicates::str::contains("words worth keeping"));
}

#[test]
fn a_non_utf8_xdg_state_home_fails() {
    use std::os::unix::ffi::OsStrExt as _;
    let (dir, root) = garden();
    let stderr = failure_stderr(
        cmd()
            .args(["edit", "z"])
            .arg("--garden")
            .arg(&root)
            .env("VISUAL", noop_editor(&dir))
            .env("XDG_STATE_HOME", std::ffi::OsStr::from_bytes(b"/bad-\xff")),
    );
    names_once(
        &stderr,
        "can't use viri's state directory",
        "/bad-\u{fffd}/viri",
    );
}

#[test]
fn the_state_directory_falls_back_to_home() {
    let (dir, root) = garden();
    let home = TempDir::new().unwrap();
    cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", noop_editor(&dir))
        .env_remove("XDG_STATE_HOME")
        .env("HOME", home.path())
        .assert()
        .failure();
    let recovery = home.path().join(".local/state/viri/recovery");
    assert_eq!(fs_err::read_dir(&recovery).unwrap().count(), 1);
}

#[test]
fn ls_outside_a_garden_fails() {
    let dir = TempDir::new().unwrap();
    cmd()
        .args(["ls"])
        .current_dir(dir.path())
        .env_remove("VISUAL")
        .assert()
        .failure()
        .stderr(predicates::str::contains("no garden found"));
}

#[test]
fn a_garden_flag_without_viri_kdl_fails() {
    let dir = TempDir::new().unwrap();
    cmd()
        .args(["ls"])
        .arg("--garden")
        .arg(dir.path())
        .assert()
        .failure()
        .stderr(predicates::str::contains("has no viri.kdl"));
}

#[test]
fn an_editor_that_exits_nonzero_fails() {
    let (dir, root) = garden();
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", script(&dir, "fail.sh", "#!/bin/sh\nexit 1\n"))
        .assert()
        .failure()
        .stderr(predicates::str::contains("the editor exited with"));
}

#[test]
fn vi_is_the_last_resort_editor() {
    let (dir, root) = garden();
    let bin = dir.path().join("bin");
    fs_err::create_dir(&bin).unwrap();
    let fake_vi = script(&dir, "bin/vi", "#!/bin/sh\nexit 0\n");
    let _ = fake_vi;
    let path = format!(
        "{}:{}",
        bin.to_str().unwrap(),
        std::env::var("PATH").unwrap_or_default()
    );
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env_remove("VISUAL")
        .env_remove("EDITOR")
        .env("PATH", path)
        .assert()
        .success();
}

#[test]
fn a_buffer_that_loses_its_fence_is_kept_with_it_restored() {
    let (dir, root) = garden();
    let editor = script(
        &dir,
        "drop-fence.sh",
        "#!/bin/sh\nsed -i.bak '1d' \"$1\" && rm \"$1.bak\"\n",
    );
    let before = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    // Deleting the opening fence makes the buffer unparseable; the kept
    // buffer gets the fence back, so recovering it untouched saves the
    // same node.
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &editor)
        .assert()
        .failure();
    recover(&root, "z", &noop_editor(&dir)).success();
    assert_eq!(
        fs_err::read_to_string(root.join("viri.kdl")).unwrap(),
        before
    );
}

#[test]
#[cfg_attr(target_os = "macos", ignore = "APFS rejects non-UTF-8 file names")]
fn a_non_utf8_working_directory_fails_cleanly() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = TempDir::new().unwrap();
    let weird = dir.path().join(std::ffi::OsStr::from_bytes(b"bad-\xff"));
    fs_err::create_dir(&weird).unwrap();
    // A garden sits at the non-UTF-8 path itself, so the walk finds it
    // but cannot express it.
    fs_err::write(weird.join("viri.kdl"), "garden \"x\"\n").unwrap();
    let stderr = failure_stderr(cmd().args(["ls"]).current_dir(&weird));
    names_once(&stderr, "can't use the enclosing garden", "bad-\u{fffd}");
}

#[test]
fn an_invalid_edit_keeps_the_buffer_and_changes_nothing() {
    let (dir, root) = garden();
    let editor = script(
        &dir,
        "validate-fail.sh",
        "#!/bin/sh\nsed -i.bak 's/^slug \"harissa\"$/slug \"Not-Kebab\"/' \"$1\" && rm \"$1.bak\"\n",
    );
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &editor)
        .assert()
        .failure()
        .stderr(predicates::str::contains("recovery"));
    let meta = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    assert!(meta.contains("slug \"harissa\""), "{meta}");
}

#[test]
fn empty_editor_variables_have_no_editor() {
    let (_dir, root) = garden();
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", "")
        .env("EDITOR", "")
        .assert()
        .failure()
        .stderr(predicates::str::contains("no editor to run"));
}

#[test]
fn skill_prints_the_guide_outside_a_garden() {
    let dir = TempDir::new().unwrap();
    cmd()
        .args(["__internal", "skill"])
        .current_dir(dir.path())
        .assert()
        .success()
        .stdout(viri::cli::SKILL_GUIDE);
}

#[test]
fn the_skill_guide_covers_every_command() {
    use clap::CommandFactory;
    let cli = viri::cli::Cli::command();
    for sub in cli.get_subcommands().filter(|sub| !sub.is_hide_set()) {
        let usage = format!("`viri {}", sub.get_name());
        assert!(
            viri::cli::SKILL_GUIDE.contains(&usage),
            "the guide never shows {usage}`"
        );
    }
}

#[test]
fn the_internal_command_is_hidden_from_help() {
    use predicates::boolean::PredicateBooleanExt;
    cmd()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicates::str::contains("__internal").not());
}

#[test]
fn version_prints_the_build_stamp() {
    cmd()
        .arg("--version")
        .assert()
        .success()
        .stdout(format!("viri {}\n", env!("VIRI_VERSION")));
}

#[test]
fn unknown_components_show_and_survive_edits() {
    let (dir, root) = garden();
    let meta = fs_err::read_to_string(root.join("viri.kdl"))
        .unwrap()
        .replace(
            "    parents \"qmplyuym\"\n",
            "    parents \"qmplyuym\"\n    (v2)restaurant \"mama\" seats=4 {\n        url \"https://example.com\"\n    }\n",
        );
    fs_err::write(root.join("viri.kdl"), &meta).unwrap();

    cmd()
        .args(["show", "z"])
        .arg("--garden")
        .arg(&root)
        .assert()
        .success()
        .stdout(predicates::str::contains(
            "parents \"qmplyuym\"\n(v2)restaurant \"mama\" seats=4 {\n    url \"https://example.com\"\n}\n---\n",
        ));

    let rename = script(
        &dir,
        "rename.sh",
        "#!/bin/sh\nsed -i.bak 's/^slug \"harissa\"$/slug harissa-paste/' \"$1\" && rm \"$1.bak\"\n",
    );
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &rename)
        .assert()
        .success();
    assert_eq!(
        fs_err::read_to_string(root.join("viri.kdl")).unwrap(),
        meta.replace("slug \"harissa\"", "slug \"harissa-paste\"")
    );
}

#[test]
fn a_misspelled_component_is_named_and_recover_fixes_it() {
    let (dir, root) = garden();
    let before = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    let typo = script(
        &dir,
        "typo.sh",
        "#!/bin/sh\nsed -i.bak '2s/^/recpie\\n/' \"$1\" && rm \"$1.bak\"\n",
    );
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", &typo)
        .assert()
        .failure()
        .stderr(predicates::str::contains(
            "recpie (line 4): unknown component",
        ));
    let (_, text) = kept(&root);
    assert!(
        text.contains("// viri: recpie (line 4): unknown component"),
        "{text}"
    );

    let fix = script(
        &dir,
        "fix.sh",
        "#!/bin/sh\nsed -i.bak '/recpie/d' \"$1\" && rm \"$1.bak\"\n",
    );
    // An edit's recovery prints nothing, as edit doesn't.
    recover(&root, "z", &fix).success().stdout("");
    assert_eq!(
        fs_err::read_to_string(root.join("viri.kdl")).unwrap(),
        before
    );
}

#[test]
fn untouched_edits_of_every_node_leave_the_garden_byte_identical() {
    let (dir, root) = garden();
    let meta = fs_err::read_to_string(root.join("viri.kdl"))
        .unwrap()
        .replace(
            "    created \"2026-11-20T14:46:41Z\"\n",
            "    created \"2026-11-20T14:46:41Z\"\n    pantry {\n        ingredient \"chili\" grams=12.5\n        step \"blend\" {\n            minutes 2\n        }\n    }\n",
        );
    fs_err::write(root.join("viri.kdl"), &meta).unwrap();
    let body = fs_err::read_to_string(root.join("zkqpmzxy harissa.viri")).unwrap();

    for prefix in ["q", "z"] {
        cmd()
            .args(["edit", prefix])
            .arg("--garden")
            .arg(&root)
            .env("VISUAL", noop_editor(&dir))
            .assert()
            .success();
    }
    assert_eq!(fs_err::read_to_string(root.join("viri.kdl")).unwrap(), meta);
    assert_eq!(
        fs_err::read_to_string(root.join("zkqpmzxy harissa.viri")).unwrap(),
        body
    );
    assert!(!root.join("qmplyuym viridian.viri").exists());
}

#[test]
fn a_failed_recover_replaces_the_kept_buffer_and_its_comments() {
    let (dir, root) = garden();
    let sed = |name: &str, from: &str, to: &str| {
        script(
            &dir,
            name,
            &format!(
                "#!/bin/sh\nsed -i.bak 's/^slug {from}$/slug {to}/' \"$1\" && rm \"$1.bak\"\n"
            ),
        )
    };
    cmd()
        .args(["edit", "z"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", sed("bad.sh", "\"harissa\"", "Bad"))
        .assert()
        .failure();
    recover(&root, "z", &sed("empty.sh", "Bad", "\"\""))
        .failure()
        .stderr(predicates::str::contains("slug (line 5): required"));
    let (_, text) = kept(&root);
    assert!(
        text.starts_with(concat!(
            "---\n",
            "// viri: 1 error(s), fix them and save again\n",
            "// viri: slug (line 5): required\n",
        )),
        "{text}"
    );
    assert_eq!(text.matches("// viri:").count(), 2, "{text}");
    assert!(text.lines().nth(4) == Some("slug \"\""), "{text}");

    // The saved slug differs from the stored one, so recover renames the
    // body file as edit would.
    recover(&root, "z", &sed("good.sh", "\"\"", "good")).success();
    assert!(root.join("zkqpmzxy good.viri").exists());
}

/// An "editor" that fills the empty `slug ""` line with a slug and a `url`
/// component pointing at `href`.
fn url_editor(dir: &TempDir, href: &str) -> Utf8PathBuf {
    script(
        dir,
        "fill-url.sh",
        &format!(
            "#!/bin/sh\nawk '$0 == \"slug \\\"\\\"\" {{ print \"slug \\\"source\\\"\"; print \"url {{\"; print \"    href \\\"{href}\\\"\"; print \"}}\"; next }} {{ print }}' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"\n"
        ),
    )
}

const RECIPE_URL: &str =
    "https://www.seriouseats.com/frijoles-charros-mexican-pinto-beans-bacon-recipe";

#[test]
fn a_url_only_node_saves_without_a_body_and_shows_back() {
    let (dir, root) = garden();
    let output = cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", url_editor(&dir, RECIPE_URL))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let prefix = stdout.split_whitespace().next().unwrap();

    let shown = cmd()
        .args(["show", prefix])
        .arg("--garden")
        .arg(&root)
        .output()
        .unwrap();
    let shown = String::from_utf8(shown.stdout).unwrap();
    assert!(shown.contains("slug \"source\"\n"), "{shown}");
    assert!(
        shown.ends_with(&format!("url {{\n    href \"{RECIPE_URL}\"\n}}\n---\n")),
        "{shown}"
    );
}

#[test]
fn a_bad_or_duplicate_href_is_rejected_at_url_href() {
    let existing = format!(
        "node \"lmnoprst\" {{\n    slug \"pantry\"\n    created \"2026-11-21T10:00:00Z\"\n    url {{\n        href \"{RECIPE_URL}\"\n    }}\n}}\n"
    );
    for (href, message) in [
        ("/relative/path", "not an absolute http or https URL"),
        (
            "ftp://example.com/file",
            "not an absolute http or https URL",
        ),
        ("mailto:me@example.com", "not an absolute http or https URL"),
        ("http://", "not an absolute http or https URL"),
        (RECIPE_URL, "another node already has the url"),
    ] {
        let (dir, root) = bare_garden("test", std::slice::from_ref(&existing));
        let before = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
        cmd()
            .args(["new"])
            .arg("--garden")
            .arg(&root)
            .env("VISUAL", url_editor(&dir, href))
            .assert()
            .failure();
        let recovery = kept_dir(&root);
        let entry = fs_err::read_dir(&recovery)
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let saved = fs_err::read_to_string(entry.path()).unwrap();
        let comment = saved
            .lines()
            .find(|line| line.starts_with("// viri: url.href (line "))
            .unwrap_or_else(|| panic!("{href}: {saved}"));
        assert!(comment.contains(message), "{comment}");
        assert_eq!(
            fs_err::read_to_string(root.join("viri.kdl")).unwrap(),
            before
        );
    }
}

/// An "editor" that fills the empty `slug ""` line with a slug, the given
/// top-level `fields`, and the given `recipe` block lines.
fn recipe_editor(dir: &TempDir, fields: &[&str], lines: &[&str]) -> Utf8PathBuf {
    let mut prints = String::from("print \"slug \\\"dinner\\\"\";");
    for field in fields {
        prints.push_str(&format!(" print \"{}\";", field.replace('"', "\\\"")));
    }
    prints.push_str(" print \"recipe {\";");
    for line in lines {
        prints.push_str(&format!(" print \"    {}\";", line.replace('"', "\\\"")));
    }
    prints.push_str(" print \"}\";");
    script(
        dir,
        "fill-recipe.sh",
        &format!(
            "#!/bin/sh\nawk '$0 == \"slug \\\"\\\"\" {{ {prints} next }} {{ print }}' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"\n"
        ),
    )
}

fn recipe_garden() -> (TempDir, Utf8PathBuf) {
    bare_garden(
        "test",
        &[
            format!(
                "node \"lmnoprst\" {{\n    slug \"source\"\n    created \"2026-11-21T10:00:00Z\"\n    url {{\n        href \"{RECIPE_URL}\"\n    }}\n}}\n"
            ),
            "node \"qrstuvwx\" {\n    slug \"plain\"\n    created \"2026-11-21T10:00:00Z\"\n}\n"
                .to_owned(),
        ],
    )
}

#[test]
fn a_recipe_saves_and_shows_back_unchanged() {
    let (dir, root) = recipe_garden();
    let lines = [
        "yield \"8 to 12 servings\"",
        "time active \"20 mins\"",
        "time cook \"65 mins\"",
    ];
    let output = cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env("VISUAL", recipe_editor(&dir, &["sources lmnoprst"], &lines))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let prefix = stdout.split_whitespace().next().unwrap();
    let shown = cmd()
        .args(["show", prefix])
        .arg("--garden")
        .arg(&root)
        .output()
        .unwrap();
    let shown = String::from_utf8(shown.stdout).unwrap();
    // The writer quotes every string, so the bare `source` typed in comes back quoted.
    let expected = "sources \"lmnoprst\"\nrecipe {\n    yield \"8 to 12 servings\"\n    time \"active\" \"20 mins\"\n    time \"cook\" \"65 mins\"\n}\n---\n";
    assert!(shown.ends_with(expected), "{shown}");
}

/// An "editor" that fills the empty `slug ""` line with a quote crediting
/// the given `sources` line, followed by the given component `lines`, and
/// writes `body` below the frontmatter.
fn quote_editor(dir: &TempDir, lines: &[&str], body: &str) -> Utf8PathBuf {
    let mut prints = String::from("print \"slug \\\"insects\\\"\";");
    for line in lines {
        prints.push_str(&format!(" print \"{}\";", line.replace('"', "\\\"")));
    }
    script(
        dir,
        "fill-quote.sh",
        &format!(
            "#!/bin/sh\nawk '$0 == \"slug \\\"\\\"\" {{ {prints} next }} {{ print }} END {{ print \"{body}\" }}' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"\n"
        ),
    )
}

#[test]
fn a_quote_cites_any_node_and_shows_back_unchanged() {
    let (dir, root) = recipe_garden();
    let output = cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env(
            "VISUAL",
            quote_editor(
                &dir,
                &["sources qrstuvwx", "quote"],
                "Specialisation is for insects.",
            ),
        )
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let prefix = stdout.split_whitespace().next().unwrap();
    let shown = cmd()
        .args(["show", prefix])
        .arg("--garden")
        .arg(&root)
        .output()
        .unwrap();
    let shown = String::from_utf8(shown.stdout).unwrap();
    let expected = "sources \"qrstuvwx\"\nquote\n---\nSpecialisation is for insects.\n";
    assert!(shown.ends_with(expected), "{shown}");
}

#[test]
fn quote_fields_are_rejected_naming_the_field() {
    let (dir, root) = recipe_garden();
    let before = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
    cmd()
        .args(["new"])
        .arg("--garden")
        .arg(&root)
        .env(
            "VISUAL",
            quote_editor(&dir, &["quote {", "    by \"Heinlein\"", "}"], ""),
        )
        .assert()
        .failure();
    let entry = fs_err::read_dir(kept_dir(&root))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    let saved = fs_err::read_to_string(entry.path()).unwrap();
    assert!(
        saved
            .lines()
            .any(|l| l.starts_with("// viri: quote.by (line 7)")),
        "{saved}"
    );
    assert_eq!(
        fs_err::read_to_string(root.join("viri.kdl")).unwrap(),
        before
    );
}

#[test]
fn bad_sources_and_recipe_fields_are_rejected_naming_the_field() {
    for (fields, lines, field) in [
        (vec!["sources zzzzzzzz"], vec![], "sources[0] (line 6)"),
        (
            vec!["sources lmnoprst lmnoprst"],
            vec![],
            "sources[1] (line 7)",
        ),
        (vec![], vec!["source lmnoprst"], "recipe.source (line 7)"),
        (vec![], vec!["yield \"\""], "recipe.yield (line "),
        (
            vec![],
            vec!["time \"\" \"5 mins\""],
            "recipe.time[0] (line ",
        ),
        (vec![], vec!["time cook \"\""], "recipe.time[0] (line "),
        (
            vec![],
            vec!["time cook \"1\"", "time cook \"2\""],
            "recipe.time[1] (line ",
        ),
    ] {
        let (dir, root) = recipe_garden();
        let before = fs_err::read_to_string(root.join("viri.kdl")).unwrap();
        cmd()
            .args(["new"])
            .arg("--garden")
            .arg(&root)
            .env("VISUAL", recipe_editor(&dir, &fields, &lines))
            .assert()
            .failure();
        let entry = fs_err::read_dir(kept_dir(&root))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        let saved = fs_err::read_to_string(entry.path()).unwrap();
        assert!(
            saved
                .lines()
                .any(|l| l.starts_with(&format!("// viri: {field}"))),
            "{lines:?}: {saved}"
        );
        assert_eq!(
            fs_err::read_to_string(root.join("viri.kdl")).unwrap(),
            before
        );
    }
}
