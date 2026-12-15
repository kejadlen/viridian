//! Integration tests for the body store against real jj repos.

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

use std::sync::Arc;

use camino::Utf8PathBuf;
use jj_lib::config::ConfigLayer;
use jj_lib::config::ConfigSource;
use jj_lib::config::StackedConfig;
use jj_lib::ref_name::WorkspaceNameBuf;
use jj_lib::repo::Repo;
use jj_lib::settings::UserSettings;
use jj_lib::workspace::DefaultWorkspaceLoaderFactory;
use jj_lib::workspace::Workspace;
use jj_lib::workspace::WorkspaceLoaderFactory as _;
use tempfile::TempDir;
use viri_core::body::Bodies;
use viri_core::id::NodeId;

fn settings() -> Arc<UserSettings> {
    let mut config = StackedConfig::with_defaults();
    let mut user = ConfigLayer::empty(ConfigSource::User);
    user.set_value("user.name", "Test").unwrap();
    user.set_value("user.email", "test@example.com").unwrap();
    user.set_value("operation.hostname", "test").unwrap();
    user.set_value("operation.username", "test").unwrap();
    config.add_layer(user);
    Arc::new(UserSettings::from_config_and_home_dir(config, None).unwrap())
}

async fn garden() -> (TempDir, Bodies) {
    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    Workspace::init_simple(&settings(), dir.path(), &WorkspaceNameBuf::from("default"))
        .await
        .unwrap();
    let bodies = Bodies::open_with(settings(), &root).await.unwrap();
    (dir, bodies)
}

fn nid(s: &str) -> NodeId {
    s.parse().unwrap()
}

/// The commit descriptions from `@` down to the root.
async fn log(bodies: &Bodies) -> Vec<String> {
    let loader = DefaultWorkspaceLoaderFactory
        .create(bodies.root().as_std_path())
        .unwrap();
    let workspace = loader
        .load(
            &settings(),
            &jj_lib::default_backend_factories::default_backend_factories(),
            &jj_lib::default_backend_factories::default_working_copy_factories(),
        )
        .unwrap();
    let repo = workspace
        .repo_loader()
        .load_at_head(Some(workspace.workspace_name()))
        .await
        .unwrap();
    let mut descriptions = Vec::new();
    let mut commit = repo
        .store()
        .get_commit_async(
            repo.view()
                .get_wc_commit_id(workspace.workspace_name())
                .unwrap(),
        )
        .await
        .unwrap();
    loop {
        descriptions.push(commit.description().to_owned());
        let Some(parent_id) = commit.parent_ids().first() else {
            break;
        };
        if *parent_id == *repo.store().root_commit_id() {
            break;
        }
        commit = repo.store().get_commit_async(parent_id).await.unwrap();
    }
    descriptions
}

#[tokio::test]
async fn writes_a_body_below_the_working_copy() {
    let (dir, mut bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let id = nid("zkqpmzxy");

    bodies
        .write_body(&id, None, "harissa", Some("first body\n"), "new")
        .await
        .unwrap();

    let file = root.join("zkqpmzxy harissa.viri");
    assert_eq!(fs_err::read_to_string(&file).unwrap(), "first body\n");
    assert_eq!(
        bodies.read_body(&id).unwrap().as_deref(),
        Some("first body\n")
    );
    assert_eq!(log(&bodies).await, vec!["", "viri: new harissa"]);
}

#[tokio::test]
async fn writes_a_changed_body_as_a_new_commit() {
    let (_dir, mut bodies) = garden().await;
    let id = nid("zkqpmzxy");
    bodies
        .write_body(&id, None, "harissa", Some("one\n"), "new")
        .await
        .unwrap();
    bodies
        .write_body(&id, Some("harissa"), "harissa", Some("two\n"), "edit")
        .await
        .unwrap();
    assert_eq!(
        log(&bodies).await,
        vec!["", "viri: edit harissa", "viri: new harissa"]
    );
}

#[tokio::test]
async fn an_unchanged_body_writes_nothing() {
    let (_dir, mut bodies) = garden().await;
    let id = nid("zkqpmzxy");
    bodies
        .write_body(&id, None, "harissa", Some("same\n"), "new")
        .await
        .unwrap();
    bodies
        .write_body(&id, Some("harissa"), "harissa", Some("same\n"), "edit")
        .await
        .unwrap();
    assert_eq!(log(&bodies).await, vec!["", "viri: new harissa"]);
}

#[tokio::test]
async fn renames_a_stale_slug_in_its_own_commit() {
    let (dir, mut bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let id = nid("zkqpmzxy");
    bodies
        .write_body(&id, None, "harissa", Some("body\n"), "new")
        .await
        .unwrap();
    bodies
        .write_body(
            &id,
            Some("harissa"),
            "harissa-recipe",
            Some("body\n"),
            "edit",
        )
        .await
        .unwrap();

    assert!(root.join("zkqpmzxy harissa-recipe.viri").is_file());
    assert!(!root.join("zkqpmzxy harissa.viri").exists());
    assert_eq!(
        log(&bodies).await,
        vec![
            "",
            "viri: rename harissa to harissa-recipe",
            "viri: new harissa"
        ]
    );
}

#[tokio::test]
async fn hand_edits_stay_in_the_working_copy() {
    let (dir, mut bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let id = nid("zkqpmzxy");

    // An uncommitted hand edit to another file, made after the last snapshot.
    bodies
        .write_body(&id, None, "harissa", Some("viri body\n"), "new")
        .await
        .unwrap();
    fs_err::write(root.join("sesame noodles.md"), "hand edit\n").unwrap();

    let other = nid("tsrqponm");
    bodies
        .write_body(&other, None, "sesame-noodles", Some("noodles\n"), "new")
        .await
        .unwrap();

    assert_eq!(
        fs_err::read_to_string(root.join("sesame noodles.md")).unwrap(),
        "hand edit\n"
    );
    assert_eq!(
        log(&bodies).await,
        vec!["", "viri: new sesame-noodles", "viri: new harissa"]
    );
}

#[tokio::test]
async fn a_hand_edit_to_the_same_body_conflicts_in_the_working_copy() {
    let (dir, mut bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let id = nid("zkqpmzxy");

    bodies
        .write_body(&id, None, "harissa", Some("viri body\n"), "new")
        .await
        .unwrap();

    // A hand edit to the same body file, unsnapshotted.
    fs_err::write(root.join("zkqpmzxy harissa.viri"), "hand body\n").unwrap();

    bodies
        .write_body(
            &id,
            Some("harissa"),
            "harissa",
            Some("new viri body\n"),
            "edit",
        )
        .await
        .unwrap();

    let on_disk = fs_err::read_to_string(root.join("zkqpmzxy harissa.viri")).unwrap();
    assert!(
        on_disk.contains("++++++"),
        "expected conflict markers on disk, got:\n{on_disk}"
    );
    assert_eq!(
        log(&bodies).await,
        vec!["", "viri: edit harissa", "viri: new harissa"]
    );
}

#[tokio::test]
async fn reads_a_missing_body_as_none() {
    let (_dir, bodies) = garden().await;
    assert_eq!(bodies.read_body(&nid("zkqpmzxy")).unwrap(), None);
}

#[tokio::test]
async fn open_fails_outside_a_jj_repo() {
    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    assert!(matches!(
        Bodies::open_with(settings(), &root).await,
        Err(viri_core::body::OpenError::Load(_))
    ));
}

#[tokio::test]
async fn read_body_fails_when_the_body_is_a_directory() {
    let (dir, bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    fs_err::create_dir(root.join("zkqpmzxy harissa.viri")).unwrap();
    let err = bodies.read_body(&nid("zkqpmzxy")).unwrap_err();
    assert!(
        matches!(err, viri_core::body::ReadBodyError::Io(_)),
        "{err:?}"
    );
    assert_eq!(chain(&err).matches("zkqpmzxy harissa.viri").count(), 1);
}

/// Every message in an error's source chain, joined, as miette shows them.
fn chain(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut source = err.source();
    while let Some(err) = source {
        out.push_str(": ");
        out.push_str(&err.to_string());
        source = err.source();
    }
    out
}

#[tokio::test]
#[cfg_attr(target_os = "macos", ignore = "APFS rejects non-UTF-8 file names")]
async fn read_body_fails_on_a_non_utf8_file_name() {
    use std::os::unix::ffi::OsStrExt as _;
    let (dir, bodies) = garden().await;
    let name = std::ffi::OsStr::from_bytes(b"zkqpmzxy bad-\xff.viri");
    fs_err::write(dir.path().join(name), "content").unwrap();
    let err = bodies.read_body(&nid("zkqpmzxy")).unwrap_err();
    assert!(
        matches!(err, viri_core::body::ReadBodyError::NonUtf8Name(_)),
        "{err:?}"
    );
    assert_eq!(chain(&err).matches("bad-").count(), 1, "{}", chain(&err));
}

#[tokio::test]
async fn write_fails_when_the_workspace_has_no_working_copy() {
    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    Workspace::init_simple(&settings(), dir.path(), &WorkspaceNameBuf::from("default"))
        .await
        .unwrap();

    let loader = DefaultWorkspaceLoaderFactory
        .create(root.as_std_path())
        .unwrap();
    let workspace = loader
        .load(
            &settings(),
            &jj_lib::default_backend_factories::default_backend_factories(),
            &jj_lib::default_backend_factories::default_working_copy_factories(),
        )
        .unwrap();
    let repo = workspace
        .repo_loader()
        .load_at_head(Some(workspace.workspace_name()))
        .await
        .unwrap();
    let mut tx = repo.start_transaction();
    tx.repo_mut()
        .remove_workspace(workspace.workspace_name())
        .await
        .unwrap();
    tx.repo_mut().rebase_descendants().await.unwrap();
    tx.commit("forget working copy").await.unwrap();
    drop(workspace);

    let mut bodies = Bodies::open_with(settings(), &root).await.unwrap();
    let id = nid("zkqpmzxy");
    assert!(matches!(
        bodies
            .write_body(&id, None, "harissa", Some("x\n"), "new")
            .await,
        Err(viri_core::body::WriteBodyError {
            kind: viri_core::body::WriteBodyErrorKind::NoWorkingCopy,
            ..
        })
    ));
}

#[tokio::test]
async fn a_concurrent_operation_reloads_the_working_copy() {
    let (dir, mut a) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let mut b = Bodies::open_with(settings(), &root).await.unwrap();

    // B advances the repo and the working-copy state past A's loaded head.
    let sesame = nid("tsrqponm");
    b.write_body(&sesame, None, "sesame-noodles", Some("n\n"), "new")
        .await
        .unwrap();

    // A still writes, reloading through B's operation.
    let id = nid("zkqpmzxy");
    a.write_body(&id, None, "harissa", Some("h\n"), "new")
        .await
        .unwrap();
    assert_eq!(a.read_body(&id).unwrap().as_deref(), Some("h\n"));
    assert_eq!(
        log(&a).await,
        vec!["", "viri: new harissa", "viri: new sesame-noodles"]
    );
}

#[tokio::test]
async fn open_fails_when_the_repo_directory_is_broken() {
    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    Workspace::init_simple(&settings(), dir.path(), &WorkspaceNameBuf::from("default"))
        .await
        .unwrap();
    fs_err::remove_dir_all(root.join(".jj").join("repo")).unwrap();
    assert!(matches!(
        Bodies::open_with(settings(), &root).await,
        Err(viri_core::body::OpenError::Load(_))
    ));
}

#[tokio::test]
async fn read_body_fails_when_two_files_claim_one_node() {
    let (dir, bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    fs_err::write(root.join("zkqpmzxy one.viri"), "one").unwrap();
    fs_err::write(root.join("zkqpmzxy two.viri"), "two").unwrap();
    let err = bodies.read_body(&nid("zkqpmzxy")).unwrap_err();
    assert!(
        matches!(err, viri_core::body::ReadBodyError::DuplicateBody { .. }),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        format!(
            "node zkqpmzxy has several body files: {root}/zkqpmzxy one.viri, {root}/zkqpmzxy two.viri"
        ),
    );
}

#[tokio::test]
async fn a_stale_working_copy_refuses_to_write() {
    use jj_lib::backend::TreeValue;
    use jj_lib::merged_tree_builder::MergedTreeBuilder;
    use jj_lib::repo_path::RepoPathBuf;

    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    Workspace::init_simple(&settings(), dir.path(), &WorkspaceNameBuf::from("default"))
        .await
        .unwrap();

    // Rewrite @'s tree and commit without updating the working-copy state,
    // leaving the on-disk state a whole operation behind.
    let loader = DefaultWorkspaceLoaderFactory
        .create(root.as_std_path())
        .unwrap();
    let workspace = loader
        .load(
            &settings(),
            &jj_lib::default_backend_factories::default_backend_factories(),
            &jj_lib::default_backend_factories::default_working_copy_factories(),
        )
        .unwrap();
    let repo = workspace
        .repo_loader()
        .load_at_head(Some(workspace.workspace_name()))
        .await
        .unwrap();
    let wc = repo
        .store()
        .get_commit_async(
            repo.view()
                .get_wc_commit_id(workspace.workspace_name())
                .unwrap(),
        )
        .await
        .unwrap();
    let mut tx = repo.start_transaction();
    let mut builder = MergedTreeBuilder::new(wc.tree());
    let path = RepoPathBuf::from_internal_string("uncommitted.txt").unwrap();
    let content = "left behind\n";
    let id = tx
        .repo()
        .store()
        .write_file(&path, &mut content.as_bytes())
        .await
        .unwrap();
    builder.set_or_remove(
        path,
        Some(TreeValue::File {
            id,
            executable: false,
            copy_id: jj_lib::backend::CopyId::placeholder(),
        }),
    );
    let tree = builder.write_tree().await.unwrap();
    let rewritten = tx
        .repo_mut()
        .rewrite_commit(&wc)
        .set_tree(tree)
        .write()
        .await
        .unwrap();
    tx.repo_mut()
        .set_wc_commit(
            workspace.workspace_name().to_owned(),
            rewritten.id().clone(),
        )
        .unwrap();
    tx.repo_mut().rebase_descendants().await.unwrap();
    tx.commit("rewrite @ without checkout").await.unwrap();
    drop(workspace);

    let mut bodies = Bodies::open_with(settings(), &root).await.unwrap();
    let err = bodies
        .write_body(&nid("zkqpmzxy"), None, "harissa", Some("x\n"), "new")
        .await
        .unwrap_err();
    assert!(
        matches!(err.kind, viri_core::body::WriteBodyErrorKind::Stale),
        "{err:?}"
    );
    assert!(
        chain(&err).starts_with(
            "failed to save the body of node zkqpmzxy: the garden's working copy is behind"
        ),
        "{}",
        chain(&err)
    );
}

#[tokio::test]
async fn clearing_a_body_deletes_its_file_in_its_own_commit() {
    let (dir, mut bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let id = nid("zkqpmzxy");
    bodies
        .write_body(&id, None, "harissa", Some("body\n"), "new")
        .await
        .unwrap();
    bodies
        .write_body(&id, Some("harissa"), "harissa", None, "edit")
        .await
        .unwrap();

    assert!(!root.join("zkqpmzxy harissa.viri").exists());
    assert_eq!(bodies.read_body(&id).unwrap(), None);
    assert_eq!(
        log(&bodies).await,
        vec!["", "viri: edit harissa", "viri: new harissa"]
    );
}

#[tokio::test]
async fn clearing_a_body_under_a_stale_slug_deletes_the_old_file() {
    let (dir, mut bodies) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let id = nid("zkqpmzxy");
    bodies
        .write_body(&id, None, "harissa", Some("body\n"), "new")
        .await
        .unwrap();
    bodies
        .write_body(&id, Some("harissa"), "harissa-recipe", None, "edit")
        .await
        .unwrap();

    assert_eq!(bodies.read_body(&id).unwrap(), None);
    assert!(!root.join("zkqpmzxy harissa.viri").exists());
    assert!(!root.join("zkqpmzxy harissa-recipe.viri").exists());
}

#[tokio::test]
async fn writing_no_body_for_a_bodiless_node_writes_nothing() {
    let (dir, mut bodies) = garden().await;
    let id = nid("zkqpmzxy");
    bodies
        .write_body(&id, None, "harissa", None, "new")
        .await
        .unwrap();
    bodies
        .write_body(&id, Some("harissa"), "harissa-recipe", None, "edit")
        .await
        .unwrap();
    assert_eq!(log(&bodies).await, vec![""]);
    assert_eq!(fs_err::read_dir(dir.path()).unwrap().count(), 1);
}
