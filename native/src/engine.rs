use super::*;
use std::collections::BTreeSet;
use unicode_casefold::UnicodeCaseFold;
pub type Files = Map<String, V>;
fn folded(n: &str) -> String {
    n.case_fold().collect()
}
pub fn detect() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let mut roots = vec![
        home.join(".steam/steam"),
        home.join(".local/share/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ];
    #[cfg(windows)]
    {
        if let Ok(path) = steam_key("SteamPath") {
            roots.push(path);
        }
        for drive in "CDEFS".chars() {
            roots.push(format!("{drive}:/Steam").into());
        }
        roots.push("C:/Program Files (x86)/Steam".into());
    }
    let re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
    for r in roots.clone() {
        if let Ok(b) = fs::read(r.join("steamapps/libraryfolders.vdf")) {
            for m in re.captures_iter(&String::from_utf8_lossy(&b)) {
                roots.push(m[1].replace("\\\\", "\\").into());
            }
        }
    }
    roots
        .into_iter()
        .map(|p| p.join("steamapps/common/Chained Beasts"))
        .find(|p| p.join("ChainedBeasts.exe").is_file())
        .unwrap_or_default()
}
#[cfg(windows)]
pub fn steam_key(key: &str) -> Result<PathBuf> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("reg.exe")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", key])
        .creation_flags(0x08000000)
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .split_once("REG_SZ")
        .context("Steam not found")?
        .1
        .trim()
        .into())
}

#[derive(Clone)]
pub struct Manager {
    pub base: PathBuf,
    pub resources: PathBuf,
    pub s: V,
    pub game: PathBuf,
}
impl Manager {
    pub fn open(base: PathBuf, resources: PathBuf) -> Result<Self> {
        let state = base.join("state.json");
        let s: V = if state.try_exists()? {
            serde_json::from_slice(&fs::read(state)?)?
        } else {
            json!({"game":detect(),"mods":{},"profiles":{"Default":[]},"current":"Default","owned":{}})
        };
        let game = PathBuf::from(s["game"].as_str().context("Invalid game folder")?);
        obj(&s["mods"])?;
        obj(&s["profiles"])?;
        obj(&s["owned"])?;
        arr(&s["profiles"][txt(&s["current"])])?;
        Ok(Self {
            base,
            resources,
            s,
            game,
        })
    }
    pub fn save(&self) -> Result<()> {
        atomic(
            &self.base.join("state.json"),
            &serde_json::to_vec_pretty(&self.s)?,
        )
    }
    pub fn active(&self) -> &Vec<V> {
        self.s["profiles"][txt(&self.s["current"])]
            .as_array()
            .unwrap()
    }
    pub fn active_mut(&mut self) -> &mut Vec<V> {
        let name = txt(&self.s["current"]).to_owned();
        self.s["profiles"][name].as_array_mut().unwrap()
    }
    pub fn blob(&self, b: &[u8]) -> Result<V> {
        let key = sha(b);
        let p = self.base.join("storage").join(&key);
        if !p.try_exists()? || fs::read(&p)? != b {
            atomic(&p, b)?;
        }
        Ok(json!(key))
    }
    pub fn read(&self, h: &V) -> Result<Vec<u8>> {
        let key = txt(h);
        ensure!(
            key.len() == 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')),
            "Invalid storage key"
        );
        let b = fs::read(self.base.join("storage").join(key))?;
        ensure!(sha(&b) == key, "Damaged storage");
        Ok(b)
    }
    pub fn path(&self, n: &str) -> Result<PathBuf> {
        safe(n)?;
        let mut p = self.game.clone();
        for part in n.split('/') {
            p.push(part);
            // Only links can redirect a validated single path component.
            // Windows junctions and other reparse points also need resolving.
            let metadata = match p.symlink_metadata() {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            #[cfg(windows)]
            let redirected = {
                use std::os::windows::fs::MetadataExt;
                metadata.file_attributes() & 0x400 != 0
            };
            #[cfg(not(windows))]
            let redirected = metadata.is_symlink();
            if redirected {
                ensure!(
                    p.canonicalize()?.starts_with(self.game.canonicalize()?),
                    "Unsafe destination"
                );
            }
        }
        ensure!(!p.is_symlink(), "Unsafe destination");
        Ok(p)
    }
    pub fn add(&mut self, mut package: Package) -> Result<String> {
        if let Some(icon) = package.icon {
            self.blob(&icon)?;
        }
        let k = txt(&package.meta["id"]).to_owned();
        let mut files = Files::new();
        for (n, b) in package.files {
            files.insert(n, self.blob(&b)?);
        }
        package.meta["files"] = V::Object(files);
        self.s["mods"][&k] = package.meta;
        Ok(k)
    }
    pub fn plan(&self) -> Result<Files> {
        let mods = &self.s["mods"];
        for (profile, ids) in obj(&self.s["profiles"])? {
            let ids = arr(ids)?;
            let enabled = ids.iter().map(txt).collect::<HashSet<_>>();
            for key in ids {
                let k = txt(key);
                ensure!(mods.get(k).is_some(), "Unknown mod {k}");
                if let Some(deps) = mods[k]["requires"].as_object() {
                    for (d, v) in deps {
                        ensure!(
                            enabled.contains(d.as_str()) && mods[d]["version"] == *v,
                            "{profile} requires {d} {} for {k}",
                            txt(v)
                        );
                    }
                }
            }
        }
        let mut wanted = Files::new();
        let mut seen = HashSet::new();
        for k in self.active() {
            for (n, h) in obj(&mods[txt(k)]["files"])? {
                ensure!(seen.insert(n.to_lowercase()), "Conflicting file {n}");
                wanted.insert(n.clone(), h.clone());
            }
        }
        Ok(wanted)
    }
    pub fn snapshot<'a>(&self, names: impl IntoIterator<Item = &'a String>) -> Result<Files> {
        let mut out = Files::new();
        for n in names {
            let path = self.path(n)?;
            let hash = if path.try_exists()? {
                self.blob(&fs::read(path)?)?
            } else {
                V::Null
            };
            out.insert(n.clone(), hash);
        }
        Ok(out)
    }
    fn write(&self, n: &str, h: &V) -> Result<()> {
        let p = self.path(n)?;
        if h.is_null() {
            if p.try_exists()? {
                fs::remove_file(p)?;
            }
        } else {
            atomic(&p, &self.read(h)?)?;
        }
        Ok(())
    }
    fn backup(&self, approved: &Files) -> Result<()> {
        let mut files = vec![];
        for (n, h) in approved {
            files.push((n.clone(), self.read(h)?));
        }
        let dest = self.base.join("backups").join(
            chrono::Local::now()
                .format("before-import-%Y%m%d-%H%M%S-%6f.zip")
                .to_string(),
        );
        atomic(&dest, &pack(files, true)?)?;
        let b = fs::read(dest)?;
        let mut z = archive(&b)?;
        for (n, h) in approved {
            ensure!(
                sha(&entry(&mut z, n, 600_000_000)?) == txt(h),
                "Backup verification failed"
            );
        }
        Ok(())
    }
    pub fn commit(&mut self, changes: Files, observed: Files, approved: Files) -> Result<()> {
        verify::guard(&self.game)?;
        let before = self.snapshot(changes.keys())?;
        for (n, h) in observed {
            ensure!(
                before.get(&n) == Some(&h),
                "File changed while installing. Retry the import: {n}"
            );
        }
        if !approved.is_empty() {
            for (n, h) in &approved {
                ensure!(
                    n.starts_with(PL)
                        && before.get(n) == Some(h)
                        && changes.get(n).is_some_and(V::is_string),
                    "File changed since confirmation: {n}"
                );
            }
            self.backup(&approved)?;
        }
        let state = self.base.join("state.json");
        let old: V = if state.try_exists()? {
            serde_json::from_slice(&fs::read(state)?)?
        } else {
            json!({"game":self.game,"mods":{},"profiles":{"Default":[]},"current":"Default","owned":{}})
        };
        ensure!(old["game"] == self.s["game"], "Game location changed");
        let mut delta = Files::new();
        let mut prior = Files::new();
        // Reuse the exact bytes checked before writing. Bound retained memory
        // even for large installations and revalidate uncached blobs on use.
        let mut staged = HashMap::new();
        let mut budget = 32 * 1024 * 1024usize;
        for (n, h) in changes {
            if before[&n] != h {
                if !h.is_null() {
                    let bytes = self.read(&h)?;
                    if bytes.len() <= budget {
                        budget -= bytes.len();
                        staged.insert(n.clone(), bytes);
                    }
                }
                prior.insert(n.clone(), before[&n].clone());
                delta.insert(n, h);
            }
        }
        if delta.is_empty() && old == self.s {
            return Ok(());
        }
        let undo = self.base.join("undo.json");
        let previous = if undo.try_exists()? {
            Some(fs::read(&undo)?)
        } else {
            None
        };
        let mut written = Vec::new();
        atomic(&undo, &serde_json::to_vec(&(&old, &prior, &delta))?)?;
        let result = (|| -> Result<()> {
            for (n, h) in &delta {
                if let Some(bytes) = staged.remove(n) {
                    atomic(&self.path(n)?, &bytes)?;
                } else {
                    self.write(n, h)?;
                }
                written.push(n);
            }
            self.save()
        })();
        if let Err(e) = result {
            self.s = old;
            for n in written.into_iter().rev() {
                self.write(n, &prior[n])?;
            }
            if let Some(b) = previous {
                atomic(&undo, &b)?;
            } else {
                fs::remove_file(undo)?;
            }
            return Err(e);
        }
        Ok(())
    }
    pub fn restore(&mut self) -> Result<()> {
        let undo = self.base.join("undo.json");
        ensure!(undo.try_exists()?, "There is no change to undo yet.");
        let (old, before, after): (V, Files, Files) = serde_json::from_slice(&fs::read(undo)?)?;
        ensure!(
            old["game"] == self.s["game"] && self.snapshot(after.keys())? == after,
            "Files changed since backup"
        );
        self.s = old;
        self.commit(before, after, Files::new())
    }
    pub fn needs_loader(&self) -> bool {
        !self.game.join("BepInEx/core/BepInEx.Core.dll").exists()
    }
    pub fn framework(&self) -> Result<Files> {
        let b = fs::read(self.resources.join("loader.zip"))?;
        ensure!(
            sha(&b) == fs::read_to_string(self.resources.join("loader.sha256"))?.trim(),
            "Invalid loader archive"
        );
        let mut z = archive(&b)?;
        let mut changes = Files::new();
        for n in z.file_names().map(str::to_owned).collect::<Vec<_>>() {
            let p = self.path(&n)?;
            let exists = p.try_exists()?;
            if exists
                && (n.starts_with(CONFIG)
                    || n.starts_with("BepInEx/interop/")
                    || n == "doorstop_config.ini")
            {
                continue;
            }
            let data = entry(&mut z, &n, 600_000_000)?;
            if exists {
                ensure!(fs::read(p)? == data, "Framework conflict: {n}");
            } else {
                changes.insert(n, self.blob(&data)?);
            }
        }
        Ok(changes)
    }
    pub fn apply(
        &mut self,
        enable: bool,
        mut changes: Files,
        approved: Files,
        configs: Files,
    ) -> Result<()> {
        let wanted = self.plan()?;
        let owned = obj(&self.s["owned"])?;
        let paths = wanted.keys().chain(owned.keys()).collect::<BTreeSet<_>>();
        ensure!(
            paths
                .iter()
                .map(|n| folded(n))
                .collect::<HashSet<_>>()
                .len()
                == paths.len(),
            "Plugin path case changed. Keep the original capitalization."
        );
        let mut observed = self.snapshot(paths)?;
        for (n, h) in &observed {
            if let Some(allowed) = approved.get(n) {
                ensure!(
                    wanted.contains_key(n) && !owned.contains_key(n) && h == allowed,
                    "File changed since confirmation: {n}"
                );
            } else {
                ensure!(
                    h.is_null() || owned.get(n) == Some(h) || wanted.get(n) == Some(h),
                    "External file conflict: {n}"
                );
            }
            changes.insert(n.clone(), wanted.get(n).cloned().unwrap_or_default());
        }
        self.s["owned"] = V::Object(wanted);
        if enable || !self.active().is_empty() {
            let n = "doorstop_config.ini";
            let b = if let Some(h) = changes.get(n) {
                self.read(h)?
            } else {
                let p = self.path(n)?;
                ensure!(p.exists(), "Install BepInEx first.");
                fs::read(p)?
            };
            static SWITCH: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
                regex::bytes::Regex::new(r"(?im-u)^enabled[ \t]*=[ \t]*(true|false)").unwrap()
            });
            ensure!(SWITCH.is_match(&b), "Unknown Doorstop configuration");
            changes.insert(
                n.into(),
                self.blob(&SWITCH.replace(&b, b"enabled = true".as_slice()))?,
            );
        }
        observed.extend(configs);
        self.commit(changes, observed, approved)
    }
}
