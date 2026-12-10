//! Against the real official marketplace: `cargo test -p hearth-plugins -- --ignored`.

#[test]
#[ignore = "network"]
fn official_marketplace() {
    let t = tempfile::tempdir().unwrap();
    // SAFETY: the only test in this binary.
    unsafe { std::env::set_var("HEARTH_SUPPORT_DIR", t.path()) };
    let m = hearth_plugins::refresh_marketplace(hearth_plugins::OFFICIAL_NAME).unwrap();
    assert!(m.error.is_none(), "{:?}", m.error);
    assert!(m.plugin_count > 50);
    let cat = hearth_plugins::catalog();
    let rel = cat.iter().find(|c| c.entry.name == "agent-sdk-dev").expect("relative plugin");
    let p = hearth_plugins::preview(&rel.marketplace, &rel.entry.name).unwrap();
    println!("relative: {} files, commands {:?}, agents {:?}", p.files, p.capabilities.commands, p.capabilities.agents);
    assert!(p.files > 0);
    let installed = hearth_plugins::install(&p.staging_id, vec![hearth_sandbox::AgentKind::Claude]).unwrap();
    assert!(!installed.tampered);
    assert_eq!(hearth_plugins::mounts(hearth_sandbox::AgentKind::Claude).len(), 1);

    let git = cat.iter().find(|c| matches!(&c.entry.source, hearth_plugins::marketplace::PluginSource::Git { path: Some(_), .. })).expect("git-subdir plugin");
    let p = hearth_plugins::preview(&git.marketplace, &git.entry.name).unwrap();
    println!("git-subdir {}: {} files, commit {:?}, executes {}, mcp {:?}", git.entry.name, p.files, p.commit, p.capabilities.executes, p.capabilities.mcp_servers);
    assert!(p.files > 0 && p.commit.is_some());
}
