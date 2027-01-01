use super::*;
use std::time::Instant;
fn sample(k: &str) -> Vec<u8> {
    pack(vec![("mod.json".into(),serde_json::to_vec(&json!({"format":1,"gameBuild":27542405,"id":k,"name":k,"version":"1.0.0","scope":"local"})).unwrap()),(format!("{PL}{k}.dll"),b"plugin".to_vec())],false).unwrap()
}

#[test]
fn packages() -> Result<()> {
    let p = Package::unpack(&sample("demo"))?;
    assert_eq!(p.meta["id"], "demo");
    for n in [
        "../mod",
        "abc./x",
        "a//x",
        "C:/ab",
        "Lpt0.dll",
        "x/con.DLL",
        "x\\mod",
    ] {
        assert!(safe(n).is_err())
    }
    for n in ["_Test + (2).dll", "日本語.cfg", "foo/bar.dll"] {
        safe(n)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires the supported closed game and bundled loader"]
fn deployment() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut m = Manager::open(
        tmp.path().join("data"),
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .into(),
    )?;
    let installed = detect();
    ensure!(
        !installed.as_os_str().is_empty(),
        "Steam installation missing"
    );
    m.game = tmp.path().join("game");
    m.s["game"] = json!(m.game);
    for n in [
        "GameAssembly.dll",
        "ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat",
    ] {
        let path = m.game.join(n);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::copy(installed.join(n), path)?;
    }
    fs::write(m.game.join("ChainedBeasts.exe"), [])?;
    m.save()?;
    let start = Instant::now();
    verify::guard(&m.game)?;
    println!("First verification {:?}", start.elapsed());
    let id = m.add(Package::unpack(&sample("demo"))?)?;
    m.active_mut().push(json!(id));
    let framework = m.framework()?;
    ensure!(framework.len() > 300, "Missing framework contents");
    m.apply(false, framework, Files::new(), Files::new())?;
    let dll = m.game.join("BepInEx/plugins/demo.dll");
    ensure!(fs::read(&dll)? == b"plugin", "Invalid deployment");
    m.s["profiles"]["Solo"] = json!([]);
    m.s["current"] = json!("Solo");
    let apply = |m: &mut Manager| m.apply(false, Files::new(), Files::new(), Files::new());
    apply(&mut m)?;
    assert!(!dll.exists());
    m.restore()?;
    assert_eq!(m.s["current"], "Default");
    assert_eq!(fs::read(&dll)?, b"plugin");
    fs::write(&dll, b"external")?;
    assert!(apply(&mut m).is_err());
    assert_eq!(fs::read(&dll)?, b"external");
    fs::write(&dll, b"plugin")?;
    m.active_mut().clear();
    apply(&mut m)?;
    let mut timings = vec![];
    let mut guard = vec![];
    for _ in 0..101 {
        let t = Instant::now();
        verify::guard(&m.game)?;
        guard.push(t.elapsed());
        let t = Instant::now();
        m.active_mut().push(json!(id));
        apply(&mut m)?;
        assert_eq!(fs::read(&dll)?, b"plugin");
        m.active_mut().clear();
        apply(&mut m)?;
        assert!(!dll.exists());
        fs::read(m.base.join("state.json"))?;
        timings.push(t.elapsed());
    }
    timings.sort();
    guard.sort();
    println!(
        "Verification median {:?}, p95 {:?}, p99 {:?}",
        guard[50], guard[95], guard[99]
    );
    println!(
        "Enable then disable median {:?}, p95 {:?}, p99 {:?}",
        timings[50], timings[95], timings[99]
    );
    Ok(())
}

#[test]
#[ignore = "cross-check with the Python reference implementation"]
fn interop() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("interop.py");
    let run = |op: &str| -> Result<()> {
        let output = std::process::Command::new("python")
            .arg(&script)
            .arg(root)
            .arg(op)
            .output()?;
        ensure!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    };
    run("send")?;
    let mut m = Manager::open(root.join("data"), root.into())?;
    let mut d = sharing::handle(&mut m, &json!({"op":"export","settings":true}))?;
    let rx = sharing::handle(
        &mut m,
        &json!({"op":"openProfile","path":root.join("reference.zip")}),
    )?;
    assert_eq!(d["doc"], rx["job"]["doc"]);
    assert_eq!(obj(&rx["embedded"])?.len(), 2);
    d.sort_all_objects();
    sharing::handle(
        &mut m,
        &json!({"op":"saveProfile","job":d,"bundle":true,"path":root.join("standalone.zip")}),
    )?;
    run("receive")
}

#[test]
#[ignore = "requires a local supported closed game"]
fn workflow() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let base = tmp.path().join("data");
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let game = tmp.path().join("sandbox");
    let open = || Manager::open(base.clone(), resources.into());
    let call = |q: V| api::command(&q, open()?);
    let mut m = open()?;
    let source = detect();
    ensure!(!source.as_os_str().is_empty(), "Game not detected");
    for n in [
        "GameAssembly.dll",
        "ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat",
    ] {
        let path = game.join(n);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::copy(source.join(n), path)?;
    }
    atomic(&game.join("ChainedBeasts.exe"), b"")?;
    atomic(&game.join("doorstop_config.ini"), b"enabled = false")?;
    atomic(&game.join("BepInEx/core/BepInEx.Core.dll"), b"installed")?;
    m.s["game"] = json!(game);
    m.game = game.clone();
    m.save()?;
    let zip = tmp.path().join("demo.zip");
    fs::write(&zip, sample("demo"))?;
    let dll = game.join("BepInEx/plugins/demo.dll");
    atomic(&dll, b"unmanaged")?;
    let review = call(json!({"op":"inspect","key":zip}))?;
    assert_eq!(
        review["approved"]["BepInEx/plugins/demo.dll"],
        sha(b"unmanaged")
    );
    let import = json!({"op":"import","key":zip,"review":review});
    fs::write(&dll, b"concurrent change")?;
    assert!(call(import.clone()).is_err());
    assert_eq!(fs::read(&dll)?, b"concurrent change");
    fs::write(&dll, b"unmanaged")?;
    call(import)?;
    let backup = fs::read_dir(base.join("backups"))?.next().unwrap()?.path();
    assert_eq!(
        entry(
            &mut archive(&fs::read(backup)?)?,
            "BepInEx/plugins/demo.dll",
            100
        )?,
        b"unmanaged"
    );
    assert_eq!(fs::read(&dll)?, b"plugin");
    call(json!({"op":"undo"}))?;
    assert_eq!(fs::read(&dll)?, b"unmanaged");
    call(json!({"op":"undo"}))?;
    assert_eq!(fs::read(&dll)?, b"plugin");
    call(json!({"op":"duplicate","key":"Solo"}))?;
    call(json!({"op":"toggle","key":"demo"}))?;
    assert!(!dll.exists());
    call(json!({"op":"rename","key":"Empty"}))?;
    call(json!({"op":"switch","key":"Default"}))?;
    assert!(dll.exists());
    call(json!({"op":"delete","key":"Empty"}))?;
    let cfg = game.join("BepInEx/config/demo.cfg");
    let old = b"\xef\xbb\xbf[A]\r\n# Setting type: Boolean\r\nEnabled = true  \r\n";
    atomic(&cfg, old)?;
    let info = call(json!({"op":"config","key":"demo.cfg"}))?;
    let update = json!({"op":"saveConfig","key":"demo.cfg","hash":info["hash"],"changes":{info["fields"][0]["index"].to_string():"false"}});
    fs::write(&cfg, b"new")?;
    assert!(call(update.clone()).is_err());
    assert_eq!(fs::read(&cfg)?, b"new");
    fs::write(&cfg, old)?;
    call(update)?;
    assert_eq!(
        fs::read_to_string(&cfg)?,
        std::str::from_utf8(old)?.replace("true", "false")
    );
    call(json!({"op":"undo"}))?;
    assert_eq!(fs::read(&cfg)?, old);
    // First write creates a plain file, so creating the child must fail.
    // Undo must still describe the preceding successful transaction.
    let mut m = open()?;
    let previous = fs::read(base.join("undo.json"))?;
    let mut changes = Files::new();
    for name in ["blocking", "blocking/child"] {
        changes.insert(name.into(), m.blob(b"test")?);
    }
    assert!(m.commit(changes, Files::new(), Files::new()).is_err());
    assert!(!game.join("blocking").exists());
    assert_eq!(fs::read(base.join("undo.json"))?, previous);
    let batch = call(json!({"op":"batch","paths":[zip]}))?;
    fs::write(&zip, sample("other"))?;
    assert!(
        call(json!({"op":"batch","paths":[zip],"batch":batch["items"],"name":"New","new":true}))
            .is_err()
    );
    assert!(open()?.s["profiles"].get("New").is_none());
    let job = call(json!({"op":"export","settings":true}))?;
    let path = tmp.path().join("bundle.zip");
    call(json!({"op":"saveProfile","job":job,"bundle":true,"path":path}))?;
    call(json!({"op":"remove","key":"demo"}))?;
    let review = call(json!({"op":"openProfile","path":path}))?;
    assert_eq!(review["missing"].as_array().unwrap().len(), 1);
    call(json!({"op":"activate","job":review["job"],"embedded":review["embedded"],"path":path}))?;
    assert!(dll.exists());
    assert_eq!(open()?.s["current"], "Default (2)");
    assert_eq!(call(json!({"op":"pending"}))?, json!([]));
    // Import two independent ZIPs in a single reviewed transaction.
    let third = tmp.path().join("third.zip");
    fs::write(&third, sample("third"))?;
    let files = json!([zip, third]);
    let review = call(json!({"op":"batch","paths":files}))?;
    assert_eq!(review["order"], json!(["other", "third"]));
    call(json!({"op":"batch","paths":files,"batch":review["items"],"name":"Together","new":true}))?;
    assert_eq!(open()?.active(), &vec![json!("other"), json!("third")]);
    for id in ["other", "third"] {
        assert_eq!(fs::read(game.join(format!("{PL}{id}.dll")))?, b"plugin");
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn atomic_respects_umask() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir()?;
    let direct = root.path().join("direct");
    let replaced = root.path().join("atomic");
    fs::write(&direct, b"one")?;
    atomic(&replaced, b"two")?;
    assert_eq!(
        direct.metadata()?.permissions().mode(),
        replaced.metadata()?.permissions().mode()
    );
    Ok(())
}
#[test]
fn broken_pending_profile_is_isolated() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut m = Manager::open(dir.path().join("data"), dir.path().into())?;
    let path = dir.path().join("demo.json");
    atomic(&path, br#"{"name":"Demo","mods":{}}"#)?;
    atomic(
        &m.base
            .join("pending")
            .join(format!("{}.json", "b".repeat(32))),
        b"bad",
    )?;
    assert_eq!(sharing::pending(&m)?[0]["invalid"], true);
    let job = sharing::handle(&mut m, &json!({"op":"openProfile","path":path}))?;
    assert_eq!(job["job"]["name"], "Demo");
    Ok(())
}

#[test]
fn save_repairs_external_edits_and_preserves_unchanged_file() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let m = Manager::open(tmp.path().join("data"), tmp.path().into())?;
    m.save()?;
    let path = m.base.join("state.json");
    let original = fs::read(&path)?;
    let stamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let set_stamp = || {
        fs::File::options()
            .write(true)
            .open(&path)?
            .set_modified(stamp)
    };
    set_stamp()?;
    m.save()?;
    assert_eq!(path.metadata()?.modified()?, stamp);
    fs::write(&path, vec![b' '; original.len()])?;
    set_stamp()?;
    m.save()?;
    assert_eq!(fs::read(&path)?, original);
    fs::remove_file(&path)?;
    m.save()?;
    assert_eq!(fs::read(&path)?, original);
    Ok(())
}
