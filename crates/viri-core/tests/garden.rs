//! Integration tests for the garden join over a real jj repo.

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

use std::collections::BTreeSet;
use std::sync::Arc;

use camino::Utf8Path;
use camino::Utf8PathBuf;
use jj_lib::config::ConfigLayer;
use jj_lib::config::ConfigSource;
use jj_lib::config::StackedConfig;
use jj_lib::ref_name::WorkspaceNameBuf;
use jj_lib::settings::UserSettings;
use jj_lib::workspace::Workspace;
use tempfile::TempDir;
use viri_core::Garden;
use viri_core::Gardens;
use viri_core::NodeId;
use viri_core::body::Bodies;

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

/// A jj workspace holding `viri_kdl`, with no bodies yet.
async fn init(viri_kdl: &str) -> (TempDir, Utf8PathBuf) {
    let dir = TempDir::new().unwrap();
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    Workspace::init_simple(&settings(), dir.path(), &WorkspaceNameBuf::from("default"))
        .await
        .unwrap();
    fs_err::write(root.join("viri.kdl"), viri_kdl).unwrap();
    (dir, root)
}

async fn garden() -> (TempDir, Garden) {
    let (dir, root) = init(concat!(
        "garden \"test\"\n",
        "\n",
        "node \"zkqpmzxy\" {\n",
        "    slug \"harissa\"\n",
        "    created \"2026-11-21T10:00:00Z\"\n",
        "}\n",
        "\n",
        "node \"tsrqponm\" {\n",
        "    slug \"pending-body\"\n",
        "    created \"2026-11-21T10:01:00Z\"\n",
        "    parents \"zkqpmzxy\"\n",
        "}\n",
    ))
    .await;

    let id: NodeId = "zkqpmzxy".parse().unwrap();
    let mut bodies = Bodies::open_with(settings(), &root).await.unwrap();
    bodies
        .write_body(&id, None, "harissa", Some("committed body\n"), "new")
        .await
        .unwrap();
    drop(bodies);

    let garden = Garden::open(&root).await.unwrap();
    (dir, garden)
}

/// A second garden whose one node shares no id with `garden()`'s.
async fn other_garden() -> (TempDir, Garden) {
    let (dir, root) = init(concat!(
        "garden \"other\"\n",
        "\n",
        "node \"nmlkzyxw\" {\n",
        "    slug \"za-atar\"\n",
        "    created \"2026-11-21T11:00:00Z\"\n",
        "}\n",
    ))
    .await;
    let garden = Garden::open(&root).await.unwrap();
    (dir, garden)
}

fn nid(s: &str) -> NodeId {
    s.parse().unwrap()
}

#[tokio::test]
async fn a_garden_reads_its_name_and_nodes_from_viri_kdl() {
    let (_dir, garden) = garden().await;
    assert_eq!(garden.name(), "test");
    assert_eq!(
        garden.ids(),
        BTreeSet::from([nid("zkqpmzxy"), nid("tsrqponm")])
    );
    let in_file_order: Vec<NodeId> = garden.nodes().map(|meta| meta.id).collect();
    assert_eq!(in_file_order, vec![nid("zkqpmzxy"), nid("tsrqponm")]);
}

#[tokio::test]
async fn gardens_span_every_garden() {
    let (_a, test) = garden().await;
    let (_b, other) = other_garden().await;
    let other_root = other.root().to_owned();
    let mut gardens = Gardens::new(vec![test, other]).unwrap();

    let names: Vec<&str> = gardens.iter().map(Garden::name).collect();
    assert_eq!(names, vec!["test", "other"]);
    assert_eq!(
        gardens.ids(),
        BTreeSet::from([nid("zkqpmzxy"), nid("tsrqponm"), nid("nmlkzyxw")])
    );
    assert_eq!(
        gardens.get_mut(&other_root).map(|g| g.name().to_owned()),
        Some("other".to_owned())
    );
    assert!(gardens.get_mut(Utf8Path::new("/nowhere")).is_none());
}

#[tokio::test]
async fn loading_an_unknown_node_fails() {
    let (_dir, garden) = garden().await;
    assert!(matches!(
        garden.load(&nid("zzzzzzzz")).await,
        Err(viri_core::garden::GardenError::UnknownNode(_))
    ));
}

#[tokio::test]
async fn saving_invalid_metadata_reports_every_error() {
    let (_dir, mut garden) = garden().await;
    let mut node = garden.load(&nid("zkqpmzxy")).await.unwrap();
    node.meta.slug = Some("Not Kebab".to_owned());
    node.meta.parents.push(nid("zzzzzzzz"));
    match garden.save(&node, "edit", Some("harissa")).await {
        Err(viri_core::garden::GardenError::Invalid(errors)) => {
            let paths: Vec<&str> = errors.iter().map(|e| e.path.as_str()).collect();
            assert_eq!(paths, vec!["slug", "parents[0]"]);
        }
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[tokio::test]
async fn a_body_pending_node_renames_through_viri() {
    let (dir, mut garden) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();

    // The node's slug changes while its body file doesn't exist yet; the
    // rename finds nothing to move and the content commit creates the file.
    let mut node = garden.load(&nid("tsrqponm")).await.unwrap();
    assert_eq!(node.body, None);
    node.meta.slug = Some("body-arrived".to_owned());
    node.body = Some("now it exists\n".to_owned());
    garden
        .save(&node, "edit", Some("pending-body"))
        .await
        .unwrap();

    assert!(root.join("tsrqponm body-arrived.viri").is_file());
    let reloaded = garden.load(&nid("tsrqponm")).await.unwrap();
    assert_eq!(reloaded.body.as_deref(), Some("now it exists\n"));
    assert_eq!(
        reloaded.meta.slug.as_deref(),
        Some("body-arrived"),
        "the metadata keeps up with the rename"
    );
}

#[tokio::test]
async fn clearing_a_body_deletes_its_file() {
    let (dir, mut garden) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let mut node = garden.load(&nid("zkqpmzxy")).await.unwrap();
    node.body = None;
    garden.save(&node, "edit", Some("harissa")).await.unwrap();

    assert!(!root.join("zkqpmzxy harissa.viri").exists());
    assert_eq!(garden.load(&nid("zkqpmzxy")).await.unwrap().body, None);
}

#[tokio::test]
async fn renaming_a_bodiless_node_creates_no_file() {
    let (dir, mut garden) = garden().await;
    let root = Utf8PathBuf::try_from(dir.path().to_owned()).unwrap();
    let mut node = garden.load(&nid("tsrqponm")).await.unwrap();
    node.meta.slug = Some("renamed".to_owned());
    garden
        .save(&node, "edit", Some("pending-body"))
        .await
        .unwrap();

    assert!(!root.join("tsrqponm renamed.viri").exists());
    assert_eq!(garden.load(&nid("tsrqponm")).await.unwrap().body, None);
}
