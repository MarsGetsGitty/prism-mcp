use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use prism_core::formats::instgroups::{groups_for_instance, read_instgroups};
use prism_core::formats::mmc_pack::{read_mmc_pack, summarize_pack};
use prism_core::formats::pw_toml::load_mod_index;
use prism_core::formats::qt_ini::parse_instance_cfg_str;
use prism_core::locks::extract_prism_dir_arg;
use prism_core::paths::{
    canonicalize_contained, is_account_firewall_path, is_live_default_dir_with,
    resolve_default_data_dir_with, resolve_prism_exe_with, strip_verbatim_prefix,
};
use prism_core::{ErrorClass, InstanceId, ModLoader, PrismDataDir, SafeRelPath};
use tempfile::TempDir;

#[test]
fn instance_id_and_safe_rel_path_reject_invalid_inputs() {
    for bad_id in [
        "",
        "a/b",
        r"a\b",
        ".",
        "..",
        "bad.",
        "bad ",
        "bad:name",
        "bad*name",
        ".prism-mcp-backups",
        "accounts",
        "Logs",
        "assets",
        "libraries",
        "meta",
        "icons",
        "themes",
    ] {
        assert!(
            InstanceId::parse(bad_id).is_err(),
            "expected '{bad_id}' to fail"
        );
    }
    let long = "a".repeat(129);
    assert!(InstanceId::parse(&long).is_err());
    assert!(InstanceId::parse("Cozy_Pack-1.21.1").is_ok());

    for bad_rel in [
        "",
        "../outside.txt",
        "/etc/passwd",
        r"C:\Windows\win.ini",
        "minecraft/./mods",
        "accounts/token.json",
        "accounts.json",
    ] {
        assert!(
            SafeRelPath::parse(bad_rel).is_err(),
            "expected rel '{bad_rel}' to fail"
        );
    }
    assert!(SafeRelPath::parse("config/jei/client.ini").is_ok());
}

#[test]
fn canonicalize_contained_blocks_accounts_and_windows_junction() -> Result<(), Box<dyn Error>> {
    let temp = TempDir::new()?;
    let data_dir = temp.path().join("prism");
    let inst_cfg = data_dir
        .join("instances")
        .join("PackA")
        .join("minecraft")
        .join("config");
    let accts_dir = data_dir.join("accounts");
    let outside_dir = temp.path().join("outside_secret");
    std::fs::create_dir_all(&inst_cfg)?;
    std::fs::create_dir_all(&accts_dir)?;
    std::fs::create_dir_all(&outside_dir)?;
    std::fs::write(data_dir.join("accounts.json"), "{}")?;
    std::fs::write(data_dir.join("accounts.json.bak"), "{}")?;
    std::fs::write(accts_dir.join("oauth.json"), "{}")?;
    std::fs::write(outside_dir.join("secret.txt"), "secret")?;

    assert!(is_account_firewall_path(Path::new("Accounts.JSON")));
    assert!(is_account_firewall_path(Path::new("sub/accounts/file")));

    let err_acct = canonicalize_contained(&data_dir, &data_dir.join("accounts.json"))
        .expect_err("accounts.json must be blocked");
    assert_eq!(err_acct.class(), ErrorClass::AccountFirewallBlocked);

    if cfg!(windows) {
        let junction_escape = inst_cfg.join("escape_link");
        let status = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &junction_escape.to_string_lossy(),
                &outside_dir.to_string_lossy(),
            ])
            .status()?;
        assert!(status.success(), "cmd /C mklink /J failed");

        let err_escape = canonicalize_contained(&data_dir, &junction_escape.join("secret.txt"))
            .expect_err("NTFS junction escaping data_dir must fail");
        assert_eq!(err_escape.class(), ErrorClass::PathViolation);

        let junction_accts = inst_cfg.join("acct_link");
        let status_acct = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &junction_accts.to_string_lossy(),
                &accts_dir.to_string_lossy(),
            ])
            .status()?;
        assert!(status_acct.success(), "cmd /C mklink /J accounts failed");

        let err_acct_link = canonicalize_contained(&data_dir, &junction_accts.join("oauth.json"))
            .expect_err("junction into accounts/ must be blocked");
        assert_eq!(
            err_acct_link.class(),
            ErrorClass::AccountFirewallBlocked
        );
    }
    Ok(())
}

#[test]
fn injectable_path_and_exe_resolution_and_verbatim_strip() -> Result<(), Box<dyn Error>> {
    let temp = TempDir::new()?;
    let cli_dir = temp.path().join("cli_prism");
    let env_dir = temp.path().join("env_prism");
    let appdata = temp.path().join("appdata");
    let live_dir = appdata.join("PrismLauncher");
    std::fs::create_dir_all(&cli_dir)?;
    std::fs::create_dir_all(&env_dir)?;
    std::fs::create_dir_all(&live_dir)?;

    let picked_cli =
        resolve_default_data_dir_with(Some(&cli_dir), Some(&env_dir), Some(&appdata))?;
    assert!(!is_live_default_dir_with(&picked_cli, Some(&appdata)));

    let picked_live = resolve_default_data_dir_with(None, None, Some(&appdata))?;
    assert!(is_live_default_dir_with(&picked_live, Some(&appdata)));
    let _checked: PrismDataDir = picked_live;

    let fake_cli_exe = temp.path().join("cli.exe");
    let fake_local = temp.path().join("local");
    let local_exe = fake_local
        .join("Programs")
        .join("PrismLauncher")
        .join("prismlauncher.exe");
    std::fs::create_dir_all(local_exe.parent().ok_or("parent missing")?)?;
    std::fs::write(&fake_cli_exe, b"")?;
    std::fs::write(&local_exe, b"")?;

    let found_cli =
        resolve_prism_exe_with(Some(&fake_cli_exe), None, None, Some(&fake_local), None);
    assert_eq!(found_cli, Some(fake_cli_exe));
    let found_local = resolve_prism_exe_with(None, None, None, Some(&fake_local), None);
    assert_eq!(found_local, Some(local_exe));
    assert_eq!(
        strip_verbatim_prefix(Path::new(r"\\?\C:\foo\bar")),
        PathBuf::from(r"C:\foo\bar")
    );
    Ok(())
}

#[test]
fn parsers_handle_prism_11_formats_and_masking_warnings() -> Result<(), Box<dyn Error>> {
    let cfg_raw = r#"[General]
ConfigVersion=1.3
InstanceType=OneSix
name="Demo Pack"
OverrideMemory=false
MinMemAlloc=1024
MaxMemAlloc=6144
OverrideJavaArgs=false
JvmArgs="-XX:+UseG1GC"
OverrideCommands=false
PreLaunchCommand="echo hi"
OverrideJavaLocation=false
JavaPath="C:/Java/bin/javaw.exe"
lastLaunchTime=1735000000000
totalTimePlayed=420

[UI]
mods_Page\Columns=@ByteArray(\x00\xff)
"#;
    let cfg = parse_instance_cfg_str(cfg_raw);
    assert_eq!(cfg.name.as_deref(), Some("Demo Pack"));
    assert_eq!(cfg.max_mem_alloc, Some(6144));
    assert_eq!(cfg.masking_warnings.len(), 4);

    let temp = TempDir::new()?;
    let mmc_path = temp.path().join("mmc-pack.json");
    std::fs::write(
        &mmc_path,
        r#"{
          "formatVersion": 1,
          "components": [
            { "uid": "net.minecraft", "version": "1.21.1" },
            { "uid": "net.neoforged", "version": "21.1.77" }
          ]
        }"#,
    )?;
    let pack = read_mmc_pack(&mmc_path)?;
    let summary = summarize_pack(&pack);
    assert_eq!(summary.mc_version.as_deref(), Some("1.21.1"));
    assert_eq!(summary.loader, ModLoader::NeoForge);
    assert_eq!(summary.loader_version.as_deref(), Some("21.1.77"));

    let missing_groups = read_instgroups(&temp.path().join("missing.json"))?;
    assert!(missing_groups.groups.is_empty());

    let groups_path = temp.path().join("instgroups.json");
    std::fs::write(
        &groups_path,
        r#"{ "formatVersion": "1", "groups": { "Holiday": { "hidden": false, "instances": ["PackA"] } } }"#,
    )?;
    let groups = read_instgroups(&groups_path)?;
    let (names, hidden) = groups_for_instance(&groups, "PackA");
    assert_eq!(names, vec!["Holiday".to_string()]);
    assert!(!hidden);

    let mods_dir = temp.path().join("mods");
    let index_dir = mods_dir.join(".index");
    std::fs::create_dir_all(&index_dir)?;
    std::fs::write(
        index_dir.join("jei.pw.toml"),
        "filename = 'jei.jar'\nname = 'Just Enough Items'\nx-prismlauncher-loaders = ['neoforge']\n[update.modrinth]\nmod-id = 'u6dXQJwZ'\nversion = 'abc'\n",
    )?;
    std::fs::write(index_dir.join("broken.pw.toml"), "filename = [unclosed")?;
    let loaded = load_mod_index(&mods_dir);
    assert!(loaded.by_filename.contains_key("jei.jar"));
    assert_eq!(loaded.warnings.len(), 1);
    Ok(())
}

#[test]
fn locks_extract_prism_dir_arg_variants() {
    let args_sp = vec![
        OsString::from("prismlauncher.exe"),
        OsString::from("-d"),
        OsString::from(r"C:\sandbox\prism"),
    ];
    assert_eq!(
        extract_prism_dir_arg(&args_sp),
        Some(PathBuf::from(r"C:\sandbox\prism"))
    );

    let args_eq = vec![
        OsString::from("prismlauncher.exe"),
        OsString::from(r"--dir=C:\sandbox\prism2"),
    ];
    assert_eq!(
        extract_prism_dir_arg(&args_eq),
        Some(PathBuf::from(r"C:\sandbox\prism2"))
    );

    let args_none = vec![OsString::from("prismlauncher.exe")];
    assert_eq!(extract_prism_dir_arg(&args_none), None);
}
