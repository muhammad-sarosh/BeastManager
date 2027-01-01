#[test]
fn perf_network() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let mut out = json!({});
    for key in ["download", "update"] {
        let mut times = vec![];
        for _ in 0..3 {
            let t = Instant::now();
            let r = if key == "download" {
                network::fetch("https://raw.githubusercontent.com/muhammad-sarosh/BeastManager/v1.4.0/README.md",2000000,false,false).map(|b|b.len())
            } else {
                network::manager_release().map(|_| 0)
            };
            let ms = t.elapsed().as_secs_f64() * 1000.;
            match r {
                Ok(n) => {
                    println!("{key} {n}");
                    times.push(ms)
                }
                Err(e) => {
                    println!("{key} {e}");
                    break;
                }
            }
        }
        out[key] = json!(times);
    }
    fs::write(base.join("RustNet.json"), serde_json::to_vec(&out)?)?;
    Ok(())
}
