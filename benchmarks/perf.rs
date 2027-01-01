#[test]
fn perf() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let root = base.parent().unwrap().parent().unwrap();
    let tmp = tempfile::tempdir_in(&base)?;
    let mut out = json!({});
    macro_rules! bench {
        ($key:expr,$n:expr,$body:block) => {{
            let mut samples = vec![];
            for _ in 0..$n {
                let t = Instant::now();
                std::hint::black_box($body);
                samples.push(t.elapsed().as_secs_f64() * 1000.);
            }
            out[$key] = json!(samples);
            fs::write(base.join("Rust.json"), serde_json::to_vec(&out)?)?;
            println!("done {}", $key);
        }};
    }
    let mut m = Manager::open(tmp.path().join("data"), root.into())?;
    m.game = tmp.path().join("game");
    m.s["game"] = json!(m.game);
    m.save()?;
    for n in [
        "GameAssembly.dll",
        "ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat",
        "ChainedBeasts.exe",
        "BepInEx/config/demo.cfg",
    ] {
        let p = m.game.join(n);
        fs::create_dir_all(p.parent().unwrap())?;
        fs::copy(base.join("fixture").join(n), p)?;
    }
    bench!("first", 1, { verify::guard(&m.game)? });
    bench!("guard", 21, { verify::guard(&m.game)? });
    bench!("loader", 3, {
        let files = m.framework()?;
        assert!(files.len() > 300);
        files.len()
    });
    let mut installs = vec![];
    for i in 0..3 {
        if i > 0 {
            m.restore()?;
        }
        assert!(!m.game.join("doorstop_config.ini").exists());
        let t = Instant::now();
        let files = m.framework()?;
        assert!(files.len() > 300);
        m.apply(false, files, Files::new(), Files::new())?;
        installs.push(t.elapsed().as_secs_f64() * 1000.);
    }
    out["install"] = json!(installs);
    let raw = fs::read(base.join("1.zip"))?;
    let big = fs::read(base.join("8.zip"))?;
    bench!("unpack", 15, { Package::unpack(&big)? });
    bench!("add", 15, { m.add(Package::unpack(&raw)?)? });
    m.s["profiles"]["Solo"] = json!([]);
    m.save()?;
    let apply = |m: &mut Manager| m.apply(false, Files::new(), Files::new(), Files::new());
    let dll = m.game.join("BepInEx/plugins/demo.dll");
    bench!("toggle", 15, {
        m.active_mut().push(json!("demo"));
        apply(&mut m)?;
        assert!(dll.is_file());
        m.active_mut().clear();
        apply(&mut m)?;
        assert!(!dll.exists());
    });
    m.active_mut().push(json!("demo"));
    apply(&mut m)?;
    bench!("switch", 11, {
        m.s["current"] = json!("Solo");
        apply(&mut m)?;
        m.s["current"] = json!("Default");
        apply(&mut m)?;
        assert!(dll.is_file());
    });
    bench!("undo", 12, { m.restore()? });
    let approved = m.snapshot([&"BepInEx/plugins/demo.dll".to_string()])?;
    bench!("backup", 9, { m.backup(&approved)? });
    bench!("rollback", 9, {
        let mut changes = Files::new();
        for n in ["blocking", "blocking/child"] {
            changes.insert(n.into(), m.blob(b"test")?);
        }
        assert!(m.commit(changes, Files::new(), Files::new()).is_err());
        assert!(!m.game.join("blocking").exists());
    });
    bench!("config", 21, {
        config::handle(&mut m, &json!({"op":"config","key":"demo.cfg"}))?
    });
    let mut on = true;
    bench!("save", 10, {
        let key = "BepInEx/config/demo.cfg";
        let old = fs::read(m.game.join(key))?;
        let new = String::from_utf8(old)?.replace(
            if on {
                "Option0 = true"
            } else {
                "Option0 = false"
            },
            if on {
                "Option0 = false"
            } else {
                "Option0 = true"
            },
        );
        on = !on;
        let mut changes = Files::new();
        changes.insert(key.into(), m.blob(new.as_bytes())?);
        m.commit(changes, Files::new(), Files::new())?;
    });
    let path = tmp.path().join("profile.zip");
    bench!("export", 21, { sharing::export(&m, false)? });
    let d = sharing::export(&m, false)?;
    bench!("bundle", 9, {
        sharing::bundle(&m, &d, &json!({"demo":true}), &path)?
    });
    bench!("import", 9, { sharing::read_profile(&path)? });
    bench!("load", 31, {
        Manager::open(base.join("ui100/data"), root.into())?
    });
    Ok(())
}
