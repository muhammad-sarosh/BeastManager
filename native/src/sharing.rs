use super::*;
use unicode_casefold::UnicodeCaseFold;
const MAX_PROFILE: u64 = 12_000_000;
const MAX_ZIP: u64 = 160_000_000;

// Fingerprints must match json.dumps(sort_keys=True,ensure_ascii=True,
// separators=(',',':')), including UTF-16 surrogate pairs.
fn fingerprint(files: &V) -> Result<String> {
    let mut sorted = files.clone();
    sorted.sort_all_objects();
    let mut ascii = String::new();
    for c in serde_json::to_string(&sorted)?.encode_utf16() {
        if c < 127 {
            ascii.push(c as u8 as char)
        } else {
            use std::fmt::Write;
            write!(&mut ascii, "\\u{c:04x}")?;
        }
    }
    Ok(sha(ascii.as_bytes()))
}
fn config(n: &str) -> Result<String> {
    safe(n)?;
    ensure!(
        !n.contains('/') && n.ends_with(".cfg") && !n.eq_ignore_ascii_case("bepinex.cfg"),
        "Invalid shared config filename"
    );
    Ok(format!("{CONFIG}{n}"))
}
fn parse(b: &[u8]) -> Result<V> {
    ensure!(b.len() <= MAX_PROFILE as usize, "Profile exceeds 12 MB");
    let mut d: V = serde_json::from_slice(b)?;
    ensure!(
        !txt(&d["name"]).trim().is_empty()
            && d.get("format").is_none_or(|v| v == 1 || v == 2)
            && d["mods"].as_object().is_some_and(|m| m.len() <= 256),
        "Invalid profile"
    );
    for name in ["party", "sources", "hashes", "settings", "names"] {
        if d.get(name).is_none() {
            d[name] = json!({});
        }
        ensure!(
            d[name]
                .as_object()
                .is_some_and(|m| m.keys().all(|k| d["mods"].get(k).is_some())),
            "Invalid profile {name}"
        );
    }
    for (k, v) in obj(&d["mods"])? {
        ensure!(
            ID.is_match(k)
                && VER.is_match(txt(v))
                && txt(v).chars().count() <= 40
                && d["party"].get(k).is_none_or(|p| p == v),
            "Invalid mod or version"
        );
        if let Some(name) = d["names"].get(k) {
            ensure!(
                name.is_string() && txt(name).chars().count() <= 80,
                "Invalid display name"
            );
        }
        if let Some(hash) = d["hashes"].get(k) {
            ensure!(
                txt(hash).len() == 64
                    && txt(hash)
                        .bytes()
                        .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f')),
                "Invalid plugin checksum"
            );
        }
        if let Some(settings) = d["settings"].get(k) {
            for (n, t) in obj(settings)? {
                config(n)?;
                ensure!(
                    t.is_string() && !txt(t).contains('\0') && txt(t).len() <= 2_000_000,
                    "Invalid or oversized config"
                );
            }
        }
    }
    Ok(d)
}
fn export(m: &Manager, settings: bool) -> Result<V> {
    let mut d = json!({"format":2,"name":m.s["current"],"mods":{},"party":{},"sources":{},"hashes":{},"settings":{},"names":{}});
    for key in m.active() {
        let k = txt(key);
        let v = &m.s["mods"][k];
        d["mods"][k] = v["version"].clone();
        d["names"][k] = v["name"].clone();
        if v["scope"] == "everyone" {
            d["party"][k] = v["version"].clone();
        }
        d["hashes"][k] = json!(fingerprint(&v["files"])?);
        if !v["updates"].is_null() {
            d["sources"][k] = v["updates"].clone();
        }
        if settings {
            for name in v["configs"].as_array().into_iter().flatten() {
                let n = txt(name);
                if n.eq_ignore_ascii_case("bepinex.cfg") {
                    continue;
                }
                let p = m.path(&config(n)?)?;
                if p.is_file() {
                    ensure!(
                        p.metadata()?.len() <= 2_000_000,
                        "Config too large. Turn off settings sharing."
                    );
                    d["settings"][k][n] = json!(fs::read_to_string(p)?);
                }
            }
        }
    }
    parse(&serde_json::to_vec_pretty(&d)?)
}
fn member(k: &str, v: &V) -> String {
    format!("mod-{k}-{}.zip", txt(v))
}
fn bundle(m: &Manager, d: &V, keys: &V, path: &Path) -> Result<()> {
    let mut outer = vec![("profile.json".into(), serde_json::to_vec_pretty(d)?)];
    let mut total = 0usize;
    for k in obj(keys)?.keys() {
        let mut meta = m.s["mods"][k].clone();
        let map = meta.as_object_mut().context("Unknown mod")?;
        let files = map.shift_remove("files").context("Missing files")?;
        let icon = map.shift_remove("iconHash");
        let mut parts = vec![("mod.json".into(), serde_json::to_vec_pretty(&meta)?)];
        if let Some(h) = icon {
            parts.push(("icon.png".into(), m.read(&h)?));
        }
        for (n, h) in obj(&files)? {
            safe(n)?;
            ensure!(n.starts_with(PL), "Unexpected plugin path");
            parts.push((n.clone(), m.read(h)?));
        }
        let raw = pack(parts, true)?;
        ensure!(raw.len() <= MAX_ZIP as usize, "Package too large: {k}");
        total += raw.len();
        ensure!(total <= 2_000_000_000, "Bundle exceeds 2 GB");
        verify(d, k, &raw)?;
        outer.push((member(k, &d["mods"][k]), raw));
    }
    atomic(path, &pack(outer, false)?)
}
fn read_profile(path: &Path) -> Result<(V, Files)> {
    let mut embedded = Files::new();
    let d = if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
    {
        use std::io::{BufReader, Seek, SeekFrom};
        let file = fs::File::open(path)?;
        ensure!(file.metadata()?.len() <= 2_100_000_000, "Bundle too large");
        let mut z = zip::ZipArchive::new(BufReader::new(file))?;
        let cd_start = z.central_directory_start();
        let entry_count = z.len();
        let doc = parse(&entry(&mut z, "profile.json", MAX_PROFILE)?)?;
        let mut total = 0;
        for (k, v) in obj(&doc["mods"])? {
            let name = member(k, v);
            if let Some(i) = z.index_for_name(&name) {
                let size = z.by_index_raw(i)?.size();
                ensure!(size <= MAX_ZIP, "Bundle too large");
                total += size;
                embedded.insert(k.clone(), json!(name));
            }
        }
        ensure!(total <= 2_000_000_000, "Bundle too large");
        ensure!(
            entry_count == embedded.len() + 1,
            "Unexpected file in profile bundle"
        );
        // Reuse the same buffered handle to count physical central-directory
        // records because the ZIP reader collapses duplicate filenames.
        let mut directory = z.into_inner();
        directory.seek(SeekFrom::Start(cd_start))?;
        for _ in 0..entry_count {
            let mut h = [0; 46];
            directory.read_exact(&mut h)?;
            ensure!(&h[..4] == b"PK\x01\x02", "Invalid ZIP directory");
            let skip: i64 = h[28..34]
                .chunks_exact(2)
                .map(|b| i64::from(u16::from_le_bytes([b[0], b[1]])))
                .sum();
            directory.seek_relative(skip)?;
        }
        let mut signature = [0; 4];
        directory.read_exact(&mut signature)?;
        ensure!(&signature != b"PK\x01\x02", "Duplicate file");
        doc
    } else {
        let len = path.metadata()?.len();
        ensure!(len <= MAX_PROFILE, "Profile exceeds 12 MB");
        parse(&fs::read(path)?)?
    };
    Ok((d, embedded))
}
fn verify(d: &V, k: &str, b: &[u8]) -> Result<Package> {
    let p = Package::expected(b, k, txt(&d["mods"][k]))?;
    if let Some(h) = d["hashes"].get(k) {
        let mut files = Files::new();
        for (n, data) in &p.files {
            files.insert(n.clone(), json!(sha(data)));
        }
        ensure!(
            fingerprint(&V::Object(files))? == txt(h),
            "Plugin files differ from the shared build"
        );
    }
    Ok(p)
}
fn reason(src: &V) -> &'static str {
    if src.is_null() || src == &json!({}) {
        "No download source"
    } else if homepage(src).is_err() {
        "Invalid source"
    } else if src["provider"] == "nexus" {
        "Nexus requires a manual download"
    } else {
        ""
    }
}
fn missing(m: &Manager, j: &V, k: &str) -> Result<bool> {
    let d = &j["doc"];
    let local = &m.s["mods"][k];
    Ok(j["staged"].get(k).is_none()
        && (local["version"] != d["mods"][k]
            || (!d["hashes"][k].is_null()
                && fingerprint(&local["files"])? != txt(&d["hashes"][k]))))
}
fn job_path(m: &Manager, j: &V) -> Result<PathBuf> {
    let id = txt(&j["id"]);
    ensure!(
        id.len() == 37
            && id.ends_with(".json")
            && id.as_bytes()[..32].iter().all(u8::is_ascii_hexdigit),
        "Invalid job"
    );
    Ok(m.base.join("pending").join(id))
}
fn save(m: &Manager, j: &V) -> Result<()> {
    atomic(&job_path(m, j)?, &serde_json::to_vec_pretty(j)?)
}
// QJsonObject sorts keys. Preserve the original JSON text across the Qt
// boundary so the profile activation order and numeric metadata survive.
fn for_ui(j: &V) -> Result<V> {
    let mut out = j.clone();
    out["encodedDocument"] = json!(serde_json::to_string(&j["doc"])?);
    Ok(out)
}
fn from_ui(j: &V) -> Result<V> {
    let mut job = j.clone();
    if let Some(map) = job.as_object_mut()
        && let Some(raw) = map.shift_remove("encodedDocument")
    {
        job["doc"] = parse(txt(&raw).as_bytes())?;
    }
    Ok(job)
}
fn describe(m: &Manager, j: &V, embedded: &Files) -> Result<V> {
    let d = &j["doc"];
    let mut lines = vec![];
    let mut need = vec![];
    for (k, v) in obj(&d["mods"])? {
        let src = &d["sources"][k];
        let installed = &m.s["mods"][k];
        let absent = missing(m, j, k)?;
        let manual = reason(src);
        let name = d["names"][k].as_str().unwrap_or(k);
        let mut detail = if let Some(h) = j["staged"].get(k) {
            let p = Package::unpack(&m.read(h)?)?;
            let source = homepage(&p.meta["updates"])?;
            format!(
                "Staged ZIP · {}",
                if source.is_empty() {
                    "Local package"
                } else {
                    &source
                }
            )
        } else if !absent {
            "Already installed".to_owned()
        } else if embedded.contains_key(k) {
            "Included in profile ZIP".into()
        } else if manual.is_empty() {
            format!("Download · {}", homepage(src)?)
        } else {
            manual.into()
        };
        if !installed.is_null() && (absent || j["staged"].get(k).is_some()) {
            detail += &format!(
                " · Replaces installed v{} across all profiles",
                txt(&installed["version"])
            );
        }
        if let Some(cfg) = d["settings"][k].as_object() {
            detail += &format!(
                "\nSettings: {}",
                cfg.keys().cloned().collect::<Vec<_>>().join(", ")
            );
        }
        if name != k {
            detail = format!("{k}   ·   {detail}");
        }
        lines.push(json!([
            format!("{name}   v{}", txt(v)),
            detail,
            absent && (!installed.is_null() || (!manual.is_empty() && !embedded.contains_key(k)))
        ]));
        if absent {
            let problem = j["errors"][k].as_str().unwrap_or(if manual.is_empty() {
                "Download needed"
            } else {
                manual
            });
            need.push(json!({"id":k,"text":format!("{name}   v{}   ·   {problem}",txt(v)),"url":if src["provider"]=="nexus"{homepage(src).unwrap_or_default()}else{String::new()}}));
        }
    }
    Ok(json!({"job":for_ui(j)?,"lines":lines,"missing":need,"embedded":embedded}))
}
pub fn pending(m: &Manager) -> Result<Vec<V>> {
    let mut jobs = vec![];
    for e in fs::read_dir(m.base.join("pending"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let id = e.file_name().to_string_lossy().to_string();
        if job_path(m, &json!({"id":id})).is_err() {
            continue;
        }
        let result = (|| -> Result<V> {
            let mut j: V = serde_json::from_slice(&fs::read(e.path())?)?;
            ensure!(j.is_object(), "Invalid job");
            j["id"] = json!(id);
            j["doc"] = parse(&serde_json::to_vec(&j["doc"])?)?;
            describe(m, &j, &Files::new())
        })();
        jobs.push(result.unwrap_or_else(|e|json!({"job":{"id":id,"name":id,"failure":format!("Cannot read pending profile: {e}")},"invalid":true,"missing":[]})));
    }
    Ok(jobs)
}

fn resolve(m: &Manager, j: &mut V, embedded: &Files, path: &str, export: bool) -> Result<()> {
    let bytes = if !embedded.is_empty() {
        ensure!(
            fs::metadata(path)?.len() <= 2_100_000_000,
            "Bundle too large"
        );
        let raw = fs::read(path)?;
        let mut z = archive(&raw)?;
        let d = parse(&entry(&mut z, "profile.json", MAX_PROFILE)?)?;
        ensure!(
            d == j["doc"] && z.len() == embedded.len() + 1,
            "Profile changed during review"
        );
        for (k, n) in embedded {
            ensure!(
                n == &member(k, &d["mods"][k]) && z.index_for_name(txt(n)).is_some(),
                "Profile changed during review"
            );
        }
        Some(raw)
    } else {
        None
    };
    let mut zip = bytes.as_deref().map(archive).transpose()?;
    j["errors"] = json!({});
    let d = j["doc"].clone();
    for (k, v) in obj(&d["mods"])? {
        if !export && !missing(m, j, k)? {
            continue;
        }
        let src = &d["sources"][k];
        let result = (|| -> Result<()> {
            let raw = if let Some(member) = embedded.get(k) {
                entry(
                    zip.as_mut().context("Missing archive")?,
                    txt(member),
                    MAX_ZIP,
                )?
            } else {
                let why = reason(src);
                ensure!(why.is_empty(), "{why}");
                network::shared_package(k, src, txt(v), d["hashes"][k].is_string())?
            };
            let p = verify(&d, k, &raw)?;
            let expected = if homepage(src).is_ok() && src != &json!({}) {
                src
            } else {
                &V::Null
            };
            ensure!(
                p.meta["updates"] == *expected,
                "Unexpected update source in bundled ZIP"
            );
            if !export {
                j["staged"][k] = m.blob(&raw)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            j["errors"][k] = json!(format!("{e:#}").chars().take(300).collect::<String>());
        }
    }
    Ok(())
}
fn activate(m: &mut Manager, j: &V) -> Result<()> {
    let d = &j["doc"];
    let name = txt(&j["name"]);
    ensure!(
        !name.trim().is_empty() && m.s["profiles"].get(name).is_none(),
        "Choose a unique profile name."
    );
    for (k, h) in obj(&j["staged"])? {
        ensure!(d["mods"].get(k).is_some(), "Unexpected package identity");
        m.add(verify(d, k, &m.read(h)?)?)?;
    }
    m.s["profiles"][name] = json!(obj(&d["mods"])?.keys().collect::<Vec<_>>());
    m.s["current"] = json!(name);
    m.plan()?;
    let mut extra = if !m.active().is_empty() && m.needs_loader() {
        m.framework()?
    } else {
        Files::new()
    };
    let mut observed = Files::new();
    let mut seen = HashSet::new();
    if j["settings"] == true {
        for (k, settings) in obj(&d["settings"])? {
            for (n, t) in obj(settings)? {
                ensure!(
                    m.s["mods"][k]["configs"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|v| v == n)),
                    "Undeclared settings file: {n}"
                );
                let path = config(n)?;
                ensure!(
                    seen.insert(path.as_str().case_fold().collect::<String>()),
                    "Duplicate settings file"
                );
                observed.extend(m.snapshot([&path])?);
                extra.insert(path, m.blob(txt(t).as_bytes())?);
            }
        }
    }
    m.apply(false, extra, Files::new(), observed)
}
fn batch(m: &mut Manager, q: &V) -> Result<V> {
    let paths = arr(&q["paths"])?;
    let mut count = 0;
    let mut total = 0u64;
    let mut batch = Files::new();
    let mut errors = vec![];
    let mut job = from_ui(&q["job"])?;
    let mut single = false;
    let adding = job.is_object();
    let install = q["batch"].is_object() && !adding;
    let name = txt(&q["name"]);
    if install {
        ensure!(
            !name.trim().is_empty() && (m.s["profiles"].get(name).is_none() == (q["new"] == true)),
            "Select a valid destination profile."
        );
        if q["new"] == true {
            m.s["profiles"][name] = json!([]);
        }
        m.s["current"] = json!(name);
    }
    for p in paths {
        let path = Path::new(txt(p));
        ensure!(path.metadata()?.len() <= 2_100_000_000, "Bundle too large");
        let raw = fs::read(path)?;
        let mut z = checked_archive(&raw, false).or_else(|err| {
            let candidate = checked_archive(&raw, true)?;
            if candidate.index_for_name("mod.json").is_some() {
                Ok(candidate)
            } else {
                Err(err)
            }
        })?;
        let direct = z.index_for_name("mod.json").is_some();
        if paths.len() == 1 && !install {
            single = direct;
            if !direct && z.index_for_name("profile.json").is_some() && !adding {
                return Ok(json!({"profile":p}));
            }
        }
        let names = if direct {
            vec![
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ]
        } else {
            z.file_names()
                .filter(|n| *n != "profile.json")
                .map(str::to_owned)
                .collect()
        };
        count += names.len();
        ensure!(!names.is_empty() && count <= 256, "Expected up to 256 mods");
        for filename in names {
            let result = (|| -> Result<()> {
                ensure!(
                    filename.to_lowercase().ends_with(".zip"),
                    "Expected mod ZIPs up to 160 MB each and 2 GB total"
                );
                let nested;
                let b = if direct {
                    raw.as_slice()
                } else {
                    nested = entry(&mut z, &filename, MAX_ZIP)?;
                    nested.as_slice()
                };
                total += b.len() as u64;
                ensure!(
                    b.len() as u64 <= MAX_ZIP && total <= 2_000_000_000,
                    "Expected mod ZIPs up to 160 MB each and 2 GB total"
                );
                let p = Package::unpack(b)?;
                let k = txt(&p.meta["id"]).to_string();
                if adding {
                    ensure!(
                        job["doc"]["mods"].get(&k).is_some() && missing(m, &job, &k)?,
                        "Not missing: {k}"
                    );
                    verify(&job["doc"], &k, b)?;
                    job["staged"][&k] = m.blob(b)?;
                    job["errors"]
                        .as_object_mut()
                        .context("Invalid job")?
                        .shift_remove(&k);
                } else {
                    ensure!(!batch.contains_key(&k), "Duplicate mod: {k}");
                    let hash = sha(b);
                    batch.insert(
                        k.clone(),
                        json!({"meta":p.meta,"hash":hash,"home":homepage(&p.meta["updates"])?}),
                    );
                    if install {
                        ensure!(q["batch"][&k]["hash"] == hash, "ZIP changed during review");
                        m.add(p)?;
                        if !m.active().iter().any(|v| v == &k) {
                            m.active_mut().push(json!(k));
                        }
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                errors.push(format!("{filename}: {e}"));
            }
        }
    }
    if adding {
        save(m, &job)?;
        return Ok(json!({"review":describe(m,&job,&Files::new())?,"errors":errors}));
    }
    ensure!(
        errors.is_empty(),
        "{}",
        errors.into_iter().take(10).collect::<Vec<_>>().join("\n")
    );
    ensure!(!batch.is_empty(), "No mod ZIPs found");
    if install {
        ensure!(
            batch.len() == obj(&q["batch"])?.len(),
            "ZIP changed during review"
        );
        m.plan()?;
        let extra = if m.needs_loader() {
            m.framework()?
        } else {
            Files::new()
        };
        m.apply(false, extra, Files::new(), Files::new())?;
    }
    Ok(json!({"single":single,"items":batch,"order":batch.keys().collect::<Vec<_>>()}))
}
pub fn handle(m: &mut Manager, q: &V) -> Result<V> {
    if q["op"] == "activate" || q["op"] == "batch" {
        let mut candidate = m.clone();
        let result = perform(&mut candidate, q)?;
        *m = candidate;
        return Ok(result);
    }
    perform(m, q)
}
fn perform(m: &mut Manager, q: &V) -> Result<V> {
    let path = txt(&q["path"]);
    let mut job = from_ui(&q["job"])?;
    match txt(&q["op"]) {
        "pending" => return Ok(json!(pending(m)?)),
        "discard" => fs::remove_file(job_path(m, &job)?)?,
        "batch" => return batch(m, q),
        "export" => {
            let d = export(m, q["settings"] == true)?;
            let mut j = json!({"doc":d});
            resolve(m, &mut j, &Files::new(), "", true)?;
            return for_ui(&j);
        }
        "saveLocal" => {
            let d = export(m, q["settings"] == true)?;
            bundle(m, &d, &d["mods"], Path::new(path))?;
        }
        "saveProfile" => {
            if let Some(settings) = q["settings"].as_bool() {
                let mut current = export(m, settings)?;
                let configs = current["settings"].take();
                current["settings"] = json!({});
                ensure!(
                    current == job["doc"],
                    "Profile changed during review. Export again."
                );
                job["doc"]["settings"] = configs;
            }
            let d = &job["doc"];
            if q["bundle"] == true {
                bundle(m, d, &job["errors"], Path::new(path))?;
            } else {
                atomic(Path::new(path), &serde_json::to_vec_pretty(d)?)?;
            }
        }
        "openProfile" => {
            let (d, embedded) = read_profile(Path::new(path))?;
            if q["compare"] == true {
                let local = export(m, false)?;
                let a = &local["party"];
                let b = &d["party"];
                let mut diff = vec![];
                for k in obj(a)?
                    .keys()
                    .chain(obj(b)?.keys())
                    .collect::<std::collections::BTreeSet<_>>()
                {
                    if a[k] != b[k] {
                        diff.push(format!(
                            "{k}   {} / {}",
                            a[k].as_str().unwrap_or("missing"),
                            b[k].as_str().unwrap_or("missing")
                        ));
                    }
                }
                return Ok(json!(if diff.is_empty() {
                    "Required versions match.".into()
                } else {
                    diff.join("\n")
                }));
            }
            let pending = pending(m)?;
            let original = txt(&d["name"]);
            let mut name = original.to_string();
            let mut i = 2;
            while m.s["profiles"].get(&name).is_some()
                || pending.iter().any(|p| p["job"]["name"] == name)
            {
                name = format!("{original} ({i})");
                i += 1;
            }
            let j = json!({"id":format!("{}.json",uuid::Uuid::new_v4().simple()),"doc":d,"name":name,"settings":true,"staged":{},"errors":{}});
            return describe(m, &j, &embedded);
        }
        "activate" => {
            job["doc"] = parse(&serde_json::to_vec(&job["doc"])?)?;
            resolve(m, &mut job, obj(&q["embedded"])?, path, false)?;
            job.as_object_mut()
                .context("Invalid job")?
                .shift_remove("failure");
            save(m, &job)?;
            for k in obj(&job["doc"]["mods"])?.keys() {
                if missing(m, &job, k)? {
                    return Ok(describe(m, &job, &Files::new())?);
                }
            }
            if let Err(e) = activate(m, &job) {
                job["failure"] = json!(e.to_string());
                save(m, &job)?;
                return Err(e);
            }
            fs::remove_file(job_path(m, &job)?)?;
        }
        _ => bail!("Unknown command"),
    }
    Ok(V::Null)
}

#[test]
fn profile_directory_rejects_shadowed_entries() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("bundle.zip");
    let doc = br#"{"name":"Demo","mods":{}}"#.to_vec();
    let valid = pack(vec![("profile.json".into(), doc.clone())], false)?;
    fs::write(&path, valid)?;
    assert_eq!(read_profile(&path)?.0["name"], "Demo");

    let mut duplicate = pack(
        vec![
            ("profile.json".into(), doc.clone()),
            ("shadow1.json".into(), doc),
        ],
        false,
    )?;
    for i in 0..=duplicate.len() - 12 {
        if &duplicate[i..i + 12] == b"shadow1.json" {
            duplicate[i..i + 12].copy_from_slice(b"profile.json");
        }
    }
    fs::write(&path, duplicate)?;
    assert!(read_profile(&path).is_err());
    Ok(())
}

#[test]
#[ignore = "requires BEAST_TEST_PROFILE and network access to the trusted test sources"]
fn download_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut m = Manager::open(dir.path().join("data"), dir.path().into())?;
    let path = std::env::var("BEAST_TEST_PROFILE")?;
    let (doc, embedded) = read_profile(Path::new(&path))?;
    let mut job = json!({"doc":doc,"staged":{}});
    resolve(&m, &mut job, &embedded, &path, false)?;
    assert_eq!(job["errors"], json!({}));
    assert_eq!(obj(&job["staged"])?.len(), 3);
    for (k, h) in obj(&job["staged"])? {
        let p = verify(&job["doc"], k, &m.read(h)?)?;
        m.add(p)?;
        m.active_mut().push(json!(k));
    }
    let local = dir.path().join("local.zip");
    handle(
        &mut m,
        &json!({"op":"saveLocal","path":local,"settings":false}),
    )?;
    let (doc, embedded) = read_profile(&local)?;
    assert_eq!(embedded.len(), 3);
    let other = Manager::open(dir.path().join("other"), dir.path().into())?;
    let mut imported = json!({"doc":doc,"staged":{}});
    resolve(
        &other,
        &mut imported,
        &embedded,
        local.to_str().unwrap(),
        false,
    )?;
    assert_eq!(imported["errors"], json!({}));
    assert_eq!(obj(&imported["staged"])?.len(), 3);
    Ok(())
}

#[test]
fn export_choices_and_offline_import() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut m = Manager::open(dir.path().join("data"), dir.path().into())?;
    m.game = dir.path().join("game");
    let config_path = m.game.join("BepInEx/config/test.cfg");
    atomic(&config_path, b"[test]\nOn = true")?;
    for id in ["one", "two"] {
        let bytes = pack(
            vec![
                (
                    "mod.json".into(),
                    serde_json::to_vec(
                        &json!({"format":1,"gameBuild":27542405,"id":id,"name":id,"version":"1.0.0","scope":"local","configs":["test.cfg"]}),
                    )?,
                ),
                (format!("{PL}{id}.dll"), b"data".to_vec()),
            ],
            false,
        )?;
        m.add(Package::unpack(&bytes)?)?;
        m.active_mut().push(json!(id));
    }
    let job = handle(&mut m, &json!({"op":"export","settings":false}))?;
    assert_eq!(obj(&job["errors"])?.len(), 2);
    let json_path = dir.path().join("profile.json");
    handle(
        &mut m,
        &json!({"op":"saveProfile","job":job,"settings":true,"path":json_path}),
    )?;
    assert_eq!(
        read_profile(&json_path)?.0["settings"]["one"]["test.cfg"],
        "[test]\nOn = true"
    );
    let zip = dir.path().join("profile.zip");
    handle(
        &mut m,
        &json!({"op":"saveLocal","settings":false,"path":zip}),
    )?;
    let (doc, embedded) = read_profile(&zip)?;
    assert_eq!(embedded.len(), 2);
    assert_eq!(doc["settings"], json!({}));
    m.active_mut().pop();
    assert!(
        handle(
            &mut m,
            &json!({"op":"saveProfile","job":job,"settings":false,"path":json_path})
        )
        .is_err()
    );
    Ok(())
}
