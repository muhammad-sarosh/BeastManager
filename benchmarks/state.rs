#[test]
fn paired_state() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let root = tempfile::tempdir_in(&base)?;
    let mut m = Manager::open(root.path().join("data"), root.path().into())?;
    m.game = root.path().join("game");
    m.s["game"] = json!(m.game);
    m.add(Package::unpack(&fs::read(base.join("1.zip"))?)?)?;
    m.active_mut().push(json!("demo"));
    m.s["profiles"]["Solo"] = json!([]);
    m.s["owned"] = json!(m.plan()?);
    m.save()?;
    let mut results = json!({});
    for mode in ["state", "edit"] {
        let mut py = Vec::new();
        let mut rs = Vec::new();
        for i in 0..10 {
            for pass in 0..2 {
                if (i + pass) % 2 == 0 {
                    let result = std::process::Command::new("python")
                        .arg(base.join("lab/state_probe.py"))
                        .arg(&m.base)
                        .arg(mode)
                        .output()?;
                    ensure!(
                        result.status.success(),
                        "{}",
                        String::from_utf8_lossy(&result.stderr)
                    );
                    py.extend(serde_json::from_slice::<Vec<f64>>(&result.stdout)?);
                } else {
                    for j in 0..10 {
                        if mode == "edit" {
                            let profiles = m.s["profiles"].as_object_mut().unwrap();
                            profiles.shift_remove(if j % 2 == 0 { "Solo" } else { "Test" });
                            profiles.insert(
                                if j % 2 == 0 { "Test" } else { "Solo" }.to_owned(),
                                json!([]),
                            );
                        }
                        let t = Instant::now();
                        m.save()?;
                        rs.push(t.elapsed().as_secs_f64() * 1000.);
                        assert_eq!(Manager::open(m.base.clone(), root.path().into())?.s, m.s);
                    }
                }
                assert_eq!(Manager::open(m.base.clone(), root.path().into())?.s, m.s);
            }
        }
        results[mode] = json!({"Python":py,"Rust":rs});
    }
    fs::write(base.join("paired.json"), serde_json::to_vec(&results)?)?;
    Ok(())
}
