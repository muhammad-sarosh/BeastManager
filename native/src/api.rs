use super::*;
use std::ffi::{CStr, CString, c_char};
pub const VERSION: &str = env!("BEAST_VERSION");

fn present(m: &Manager) -> Result<V> {
    let mut mods = Vec::new();
    let active_set: HashSet<&str> = m.active().iter().map(txt).collect();
    let has_game_dir = m.game.is_dir();
    for (k, meta) in obj(&m.s["mods"])? {
        let mut info = meta.clone();
        info["id"] = json!(k);
        info["home"] = json!(homepage(&meta["updates"])?);
        info["enabled"] = json!(active_set.contains(k.as_str()));
        if let Some(h) = meta.get("iconHash") {
            m.read(h)?;
            info["icon"] = json!(m.base.join("storage").join(txt(h)));
        }
        let mut configs = vec![];
        if has_game_dir {
            for n in meta["configs"].as_array().into_iter().flatten() {
                let p = m.path(&format!("{CONFIG}{}", txt(n)))?;
                if p.is_file() {
                    configs.push(n);
                }
            }
        }
        info["availableConfigs"] = json!(configs);
        mods.push(info);
    }
    let mut configs = fs::read_dir(m.game.join(CONFIG))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".cfg"))
        .collect::<Vec<_>>();
    configs.sort();
    let profiles = obj(&m.s["profiles"])?
        .iter()
        .map(|(name, ids)| json!({"name":name,"ids":ids}))
        .collect::<Vec<_>>();
    Ok(
        json!({"current":m.s["current"],"active":m.active(),"mods":mods,"profiles":profiles,"configs":configs,"game":m.game,"detected":m.game.join("ChainedBeasts.exe").exists(),"loader":!m.needs_loader(),"doorstop":m.game.join("doorstop_config.ini").exists(),"auto":!m.base.join("no-startup-check").exists(),"owned":!obj(&m.s["owned"])?.is_empty(),"version":VERSION}),
    )
}

fn dispatch(q: &V) -> Result<V> {
    if q["op"] == "validate" {
        return Ok(config::error(q));
    }
    let (base, resources) = locations()?;
    if matches!(txt(&q["op"]), "prepare" | "install" | "ready" | "finish") {
        return update::handle(q, &resources);
    }
    command(q, Manager::open(base, resources)?)
}
pub(super) fn command(q: &V, mut m: Manager) -> Result<V> {
    let action = txt(&q["op"]);
    let k = txt(&q["key"]);
    let current = txt(&m.s["current"]).to_string();
    let mut extra = Files::new();
    let mut approved = Files::new();
    match action {
        "config" | "draft" | "saveConfig" => return config::handle(&mut m, q),
        "check" => return network::check(&m),
        "update" => {
            for r in arr(&q["releases"])? {
                let id = txt(&r["id"]);
                let old = &m.s["mods"][id];
                ensure!(
                    old["version"] == r["previous"] && old["updates"] == r["source"],
                    "Library changed. Check updates again."
                );
                let bytes = network::retrieve(r, false)?;
                m.add(Package::unpack(&bytes)?)?;
            }
        }
        "view" => return present(&m),
        "auto" => {
            let flag = m.base.join("no-startup-check");
            if flag.try_exists()? {
                fs::remove_file(flag)?;
            } else {
                atomic(&flag, b"1")?;
            }
            return Ok(V::Null);
        }
        "choose" => {
            let p = PathBuf::from(k);
            ensure!(p.join("ChainedBeasts.exe").is_file(), "Invalid game folder");
            if p.canonicalize().ok() == m.game.canonicalize().ok() {
                return Ok(V::Null);
            }
            if !obj(&m.s["owned"])?.is_empty() {
                let mut name = "New installation".to_string();
                while m.s["profiles"].get(&name).is_some() {
                    name.push_str(" +");
                }
                m.s["profiles"][&name] = json!([]);
                m.s["current"] = json!(name);
                m.apply(false, Files::new(), Files::new(), Files::new())?;
            }
            m.s["game"] = json!(p);
            m.save()?;
            return Ok(V::Null);
        }
        "undo" => {
            m.restore()?;
            return Ok(V::Null);
        }
        "duplicate" | "rename" => {
            ensure!(
                !k.trim().is_empty() && m.s["profiles"].get(k).is_none(),
                "Choose a unique name."
            );
            let ids = m.s["profiles"][&current].clone();
            if action == "rename" {
                m.s["profiles"]
                    .as_object_mut()
                    .unwrap()
                    .shift_remove(&current);
            }
            m.s["profiles"][k] = ids;
            m.s["current"] = json!(k);
        }
        "switch" => {
            ensure!(m.s["profiles"].get(k).is_some(), "Unknown profile");
            m.s["current"] = json!(k);
        }
        "delete" => {
            ensure!(k != current, "Cannot delete the active profile");
            m.s["profiles"].as_object_mut().unwrap().shift_remove(k);
        }
        "remove" => {
            for ids in m.s["profiles"].as_object_mut().unwrap().values_mut() {
                ids.as_array_mut()
                    .context("Invalid profile")?
                    .retain(|id| id != k);
            }
            m.s["mods"].as_object_mut().unwrap().shift_remove(k);
        }
        "toggle" => {
            ensure!(m.s["mods"].get(k).is_some(), "Unknown mod");
            if m.active().iter().any(|id| id == k) {
                m.active_mut().retain(|id| id != k);
            } else {
                m.active_mut().push(json!(k));
            }
        }
        "repair" => {
            extra = m.framework()?;
        }
        "vanilla" if !m.game.join("doorstop_config.ini").is_file() => {
            verify::guard(&m.game)?;
            return Ok(V::Null);
        }
        "launch" | "vanilla" => {}
        "inspect" | "import" => {
            ensure!(fs::metadata(k)?.len() < 160_000_000, "Package too large");
            let bytes = fs::read(k)?;
            let hash = sha(&bytes);
            let package = Package::unpack(&bytes)?;
            let id = txt(&package.meta["id"]);
            if action == "inspect" {
                use unicode_casefold::UnicodeCaseFold;
                let mut tracked = HashSet::new();
                for meta in obj(&m.s["mods"])?.values() {
                    for n in obj(&meta["files"])?.keys() {
                        tracked.insert(n.as_str().case_fold().collect::<String>());
                    }
                }
                let mut same = true;
                for (n, b) in &package.files {
                    let p = m.path(n)?;
                    if !p.is_file() {
                        same = false;
                        continue;
                    }
                    let installed = fs::read(p)?;
                    if installed != *b {
                        same = false;
                        if !tracked.contains(&n.as_str().case_fold().collect::<String>())
                            && m.s["mods"].get(id).is_none()
                        {
                            approved.insert(n.clone(), json!(sha(&installed)));
                        }
                    }
                }
                return Ok(
                    json!({"meta":package.meta,"home":homepage(&package.meta["updates"])?,"same":same,"approved":approved,"hash":hash,"old":m.s["mods"][id]}),
                );
            }
            ensure!(
                q["review"]["hash"] == hash && m.s["mods"][id] == q["review"]["old"],
                "ZIP changed during review"
            );
            approved = obj(&q["review"]["approved"])?.clone();
            let new = m.s["mods"].get(id).is_none();
            let id = m.add(package)?;
            if new {
                m.active_mut().push(json!(id));
            }
        }
        _ => return sharing::handle(&mut m, q),
    }
    if q["install"] == true && (m.needs_loader() || action == "launch") {
        extra = m.framework()?;
    }
    m.apply(
        matches!(action, "launch" | "vanilla"),
        extra,
        approved,
        Files::new(),
    )?;
    Ok(V::Null)
}

// The bridge owns each returned UTF-8 JSON buffer until it calls release().
#[unsafe(no_mangle)]
unsafe extern "C" fn request(input: *const c_char) -> *mut c_char {
    let response = std::panic::catch_unwind(|| -> Result<V> {
        let raw = unsafe { CStr::from_ptr(input) }.to_bytes();
        dispatch(&serde_json::from_slice(raw)?)
    });
    let out = match response {
        Ok(Ok(v)) => json!({"result":v}),
        Ok(Err(e)) => json!({"error":format!("{e:#}")}),
        Err(_) => json!({"error":"Invalid manager state"}),
    };
    CString::new(out.to_string()).unwrap().into_raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn release(input: *mut c_char) {
    drop(unsafe { CString::from_raw(input) })
}
