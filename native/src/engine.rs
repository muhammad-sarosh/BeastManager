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

// Fast recursive-descent parser for state.json that pre-sizes IndexMaps and
// falls back to serde_json on escapes/floats or any edge syntax.
fn parse_state_json(raw: &[u8]) -> Result<V> {
    struct Parser<'a> {
        b: &'a [u8],
        p: usize,
    }
    impl<'a> Parser<'a> {
        #[inline]
        fn ws(&mut self) {
            while let Some(&c) = self.b.get(self.p) {
                if matches!(c, b' ' | b'\n' | b'\r' | b'\t') {
                    self.p += 1;
                } else {
                    break;
                }
            }
        }
        #[inline]
        fn string(&mut self) -> Option<String> {
            if *self.b.get(self.p)? != b'"' {
                return None;
            }
            self.p += 1;
            let start = self.p;
            while let Some(&c) = self.b.get(self.p) {
                if c == b'"' {
                    let s = std::str::from_utf8(&self.b[start..self.p]).ok()?.to_owned();
                    self.p += 1;
                    return Some(s);
                }
                if c == b'\\' || c < 0x20 {
                    break;
                }
                self.p += 1;
            }
            let mut out = String::from_utf8(self.b[start..self.p].to_vec()).ok()?;
            while let Some(&c) = self.b.get(self.p) {
                if c == b'"' {
                    self.p += 1;
                    return Some(out);
                }
                if c < 0x20 {
                    return None;
                }
                if c == b'\\' {
                    self.p += 1;
                    let esc = *self.b.get(self.p)?;
                    self.p += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        _ => return None,
                    }
                } else {
                    let seg = self.p;
                    while let Some(&x) = self.b.get(self.p) {
                        if x == b'"' || x == b'\\' || x < 0x20 {
                            break;
                        }
                        self.p += 1;
                    }
                    out.push_str(std::str::from_utf8(&self.b[seg..self.p]).ok()?);
                }
            }
            None
        }
        fn value(&mut self, hint: usize, depth: u8) -> Option<V> {
            if depth > 64 {
                return None;
            }
            self.ws();
            match *self.b.get(self.p)? {
                b'"' => Some(V::String(self.string()?)),
                b'{' => {
                    self.p += 1;
                    self.ws();
                    let mut map = Map::with_capacity(hint);
                    if self.b.get(self.p) == Some(&b'}') {
                        self.p += 1;
                        return Some(V::Object(map));
                    }
                    loop {
                        self.ws();
                        let k = self.string()?;
                        self.ws();
                        if *self.b.get(self.p)? != b':' {
                            return None;
                        }
                        self.p += 1;
                        let child_hint = if k == "mods" || k == "owned" {
                            (self.b.len() / 256).clamp(8, 256)
                        } else if k == "files" || k == "profiles" {
                            2
                        } else {
                            8
                        };
                        let v = self.value(child_hint, depth + 1)?;
                        map.insert(k, v);
                        self.ws();
                        match *self.b.get(self.p)? {
                            b',' => self.p += 1,
                            b'}' => {
                                self.p += 1;
                                return Some(V::Object(map));
                            }
                            _ => return None,
                        }
                    }
                }
                b'[' => {
                    self.p += 1;
                    self.ws();
                    let mut arr = Vec::new();
                    if self.b.get(self.p) == Some(&b']') {
                        self.p += 1;
                        return Some(V::Array(arr));
                    }
                    loop {
                        arr.push(self.value(0, depth + 1)?);
                        self.ws();
                        match *self.b.get(self.p)? {
                            b',' => self.p += 1,
                            b']' => {
                                self.p += 1;
                                return Some(V::Array(arr));
                            }
                            _ => return None,
                        }
                    }
                }
                b't' if self.b.get(self.p..self.p + 4) == Some(b"true") => {
                    self.p += 4;
                    Some(V::Bool(true))
                }
                b'f' if self.b.get(self.p..self.p + 5) == Some(b"false") => {
                    self.p += 5;
                    Some(V::Bool(false))
                }
                b'n' if self.b.get(self.p..self.p + 4) == Some(b"null") => {
                    self.p += 4;
                    Some(V::Null)
                }
                b'0'..=b'9' => {
                    let start = self.p;
                    let mut n = 0u64;
                    while let Some(&c) = self.b.get(self.p) {
                        if c.is_ascii_digit() {
                            n = n.checked_mul(10)?.checked_add((c - b'0') as u64)?;
                            self.p += 1;
                        } else if matches!(c, b'.' | b'e' | b'E') {
                            return None;
                        } else {
                            break;
                        }
                    }
                    if self.p - start > 1 && self.b[start] == b'0' {
                        return None;
                    }
                    Some(V::from(n))
                }
                _ => None,
            }
        }
    }
    let mut parser = Parser { b: raw, p: 0 };
    if let Some(v) = parser.value(5, 0) {
        parser.ws();
        if parser.p == raw.len() {
            return Ok(v);
        }
    }
    Ok(serde_json::from_slice(raw)?)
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
        let s: V = match fs::read(&state) {
            Ok(bytes) => parse_state_json(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                json!({"game":detect(),"mods":{},"profiles":{"Default":[]},"current":"Default","owned":{}})
            }
            Err(e) => return Err(e.into()),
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
        let path = self.base.join("state.json");
        let mut bytes = Vec::with_capacity(512);
        serde_json::to_writer_pretty(&mut bytes, &self.s)?;
        // A repeat save must also repair a missing or externally edited file.
        // Never infer equality from in-memory state or timestamps.
        if Self::file_matches(&path, &bytes) {
            return Ok(());
        }
        atomic(&path, &bytes)
    }
    #[cfg(windows)]
    fn file_matches(path: &Path, expected: &[u8]) -> bool {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let Ok(mut file) = fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
        else {
            return false;
        };
        let Ok(meta) = file.metadata() else {
            return false;
        };
        let attrs = meta.file_attributes();
        if attrs & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
            || meta.len() != expected.len() as u64
        {
            return false;
        }
        let mut buf = vec![0u8; expected.len()];
        file.read_exact(&mut buf).is_ok() && buf == expected
    }
    #[cfg(not(windows))]
    fn file_matches(path: &Path, expected: &[u8]) -> bool {
        path.symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == expected.len() as u64)
            && fs::read(path).is_ok_and(|current| current == expected)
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
        self.blob_with_key(b, sha(b))
    }
    fn blob_with_key(&self, b: &[u8], key: String) -> Result<V> {
        let p = self.base.join("storage").join(&key);
        if !matches!(fs::read(&p), Ok(existing) if existing == b) {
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
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::{
                Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND},
                Storage::FileSystem::{
                    FILE_ATTRIBUTE_REPARSE_POINT, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
                },
            };
            let mut wide = Vec::with_capacity(p.as_os_str().len() + n.len() + 2);
            let mut game_canon: Option<PathBuf> = None;
            let mut parts = n.split('/').peekable();
            while let Some(part) = parts.next() {
                p.push(part);
                wide.clear();
                wide.extend(p.as_os_str().encode_wide());
                wide.push(0);
                let attrs = unsafe { GetFileAttributesW(wide.as_ptr()) };
                if attrs == INVALID_FILE_ATTRIBUTES {
                    let err = std::io::Error::last_os_error();
                    if matches!(
                        err.raw_os_error().map(|e| e as u32),
                        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
                    ) {
                        continue;
                    }
                    return Err(err.into());
                }
                if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    if parts.peek().is_none() && p.is_symlink() {
                        bail!("Unsafe destination");
                    }
                    let root = match &game_canon {
                        Some(r) => r,
                        None => game_canon.insert(self.game.canonicalize()?),
                    };
                    ensure!(p.canonicalize()?.starts_with(root), "Unsafe destination");
                }
            }
            Ok(p)
        }
        #[cfg(not(windows))]
        {
            let mut last_symlink = false;
            for part in n.split('/') {
                p.push(part);
                last_symlink = false;
                let metadata = match p.symlink_metadata() {
                    Ok(m) => m,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e.into()),
                };
                if metadata.is_symlink() {
                    last_symlink = true;
                    ensure!(
                        p.canonicalize()?.starts_with(self.game.canonicalize()?),
                        "Unsafe destination"
                    );
                }
            }
            ensure!(!last_symlink, "Unsafe destination");
            Ok(p)
        }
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
        self.snapshot_with_known(names, &HashSet::new())
    }
    fn snapshot_with_known<'a>(
        &self,
        names: impl IntoIterator<Item = &'a String>,
        known_blobs: &HashSet<String>,
    ) -> Result<Files> {
        let list: Vec<&String> = names.into_iter().collect();
        if list.len() > 4 {
            use rayon::prelude::*;
            let pairs: Result<Vec<(String, V)>> = list
                .par_iter()
                .map(|n| {
                    let path = self.path(n)?;
                    let hash = match fs::read(path) {
                        Ok(bytes) => {
                            let key = sha(&bytes);
                            if known_blobs.contains(&key) {
                                json!(key)
                            } else {
                                self.blob_with_key(&bytes, key)?
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => V::Null,
                        Err(e) => return Err(e.into()),
                    };
                    Ok(((*n).clone(), hash))
                })
                .collect();
            let mut out = Files::new();
            for (n, h) in pairs? {
                out.insert(n, h);
            }
            return Ok(out);
        }
        let mut out = Files::new();
        for n in list {
            let path = self.path(n)?;
            let hash = match fs::read(path) {
                Ok(bytes) => {
                    let key = sha(&bytes);
                    if known_blobs.contains(&key) {
                        json!(key)
                    } else {
                        self.blob_with_key(&bytes, key)?
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => V::Null,
                Err(e) => return Err(e.into()),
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
        self.commit_verified(changes, observed, approved, &HashSet::new())
    }

    fn commit_verified(
        &mut self,
        changes: Files,
        observed: Files,
        approved: Files,
        known_blobs: &HashSet<String>,
    ) -> Result<()> {
        let before = self.snapshot_with_known(changes.keys(), known_blobs)?;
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
        let old: V = match fs::read(&state) {
            Ok(bytes) => parse_state_json(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                json!({"game":self.game,"mods":{},"profiles":{"Default":[]},"current":"Default","owned":{}})
            }
            Err(e) => return Err(e.into()),
        };
        ensure!(old["game"] == self.s["game"], "Game location changed");
        let mut delta = Files::new();
        let mut prior = Files::new();
        for (n, h) in changes {
            if before[&n] != h {
                prior.insert(n.clone(), before[&n].clone());
                delta.insert(n, h);
            }
        }
        if delta.is_empty() && old == self.s {
            return Ok(());
        }
        // Validate every staged blob before touching game files or undo.json.
        // Bound retained memory while reading bulk installs in parallel.
        let mut staged = HashMap::new();
        let budget = 64 * 1024 * 1024usize;
        if delta.len() > 4 {
            use rayon::prelude::*;
            let unique_keys: Vec<&V> = {
                let mut seen = HashSet::new();
                delta
                    .values()
                    .filter(|h| !h.is_null() && seen.insert(txt(h)))
                    .collect()
            };
            let loaded: Result<Vec<(String, Vec<u8>)>> = unique_keys
                .par_iter()
                .map(|h| Ok((txt(h).to_owned(), self.read(h)?)))
                .collect();
            let mut total = 0usize;
            for (k, bytes) in loaded? {
                if total + bytes.len() <= budget {
                    total += bytes.len();
                    staged.insert(k, bytes);
                }
            }
        } else {
            let mut total = 0usize;
            for h in delta.values() {
                if !h.is_null() && !staged.contains_key(txt(h)) {
                    let bytes = self.read(h)?;
                    if total + bytes.len() <= budget {
                        total += bytes.len();
                        staged.insert(txt(h).to_owned(), bytes);
                    }
                }
            }
        }
        let undo = self.base.join("undo.json");
        let previous = match fs::read(&undo) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let mut written: Vec<&String> = Vec::new();
        atomic(&undo, &serde_json::to_vec(&(&old, &prior, &delta))?)?;
        let parallel_ok = delta.len() > 4 && {
            let mut sorted: Vec<&str> = delta.keys().map(String::as_str).collect();
            sorted.sort_unstable();
            !sorted.windows(2).any(|w| {
                w[1].starts_with(w[0]) && w[1].as_bytes().get(w[0].len()) == Some(&b'/')
            })
        };
        let result = (|| -> Result<()> {
            if parallel_ok {
                use rayon::prelude::*;
                use std::sync::Mutex;
                let mut entries = Vec::with_capacity(delta.len());
                let mut parents = HashSet::new();
                for (n, h) in &delta {
                    let p = self.path(n)?;
                    if !h.is_null()
                        && let Some(parent) = p.parent()
                    {
                        parents.insert(parent.to_path_buf());
                    }
                    entries.push((n, h, p));
                }
                for parent in parents {
                    fs::create_dir_all(parent)?;
                }
                let touched = Mutex::new(Vec::with_capacity(entries.len()));
                let write_res: Result<()> = entries.par_iter().try_for_each(|(n, h, p)| {
                    if h.is_null() {
                        if p.try_exists()? {
                            fs::remove_file(p)?;
                        }
                    } else if let Some(bytes) = staged.get(txt(h)) {
                        atomic(p, bytes)?;
                    } else {
                        atomic(p, &self.read(h)?)?;
                    }
                    touched.lock().unwrap().push(*n);
                    Ok(())
                });
                written.extend(touched.into_inner().unwrap());
                write_res?;
            } else {
                for (n, h) in &delta {
                    if !h.is_null()
                        && let Some(bytes) = staged.get(txt(h))
                    {
                        atomic(&self.path(n)?, bytes)?;
                    } else {
                        self.write(n, h)?;
                    }
                    written.push(n);
                }
            }
            if old == self.s {
                self.save()
            } else {
                let mut buf = Vec::with_capacity(512);
                serde_json::to_writer_pretty(&mut buf, &self.s)?;
                atomic(&state, &buf)
            }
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
        use rayon::prelude::*;
        let b = fs::read(self.resources.join("loader.zip"))?;
        ensure!(
            sha(&b) == fs::read_to_string(self.resources.join("loader.sha256"))?.trim(),
            "Invalid loader archive"
        );
        let z = archive(&b)?;
        let names = z.file_names().map(str::to_owned).collect::<Vec<_>>();
        drop(z);
        fs::create_dir_all(self.base.join("storage"))?;
        let extracted: Result<Vec<Option<(String, String, Vec<u8>)>>> = names
            .par_iter()
            .map_init(
                || zip::ZipArchive::new(Cursor::new(b.as_slice())).unwrap(),
                |z, n| {
                    let p = self.path(n)?;
                    let exists = p.try_exists()?;
                    if exists
                        && (n.starts_with(CONFIG)
                            || n.starts_with("BepInEx/interop/")
                            || n == "doorstop_config.ini")
                    {
                        return Ok(None);
                    }
                    let data = entry(z, n, 600_000_000)?;
                    if exists {
                        ensure!(fs::read(p)? == data, "Framework conflict: {n}");
                        Ok(None)
                    } else {
                        let key = sha(&data);
                        Ok(Some((n.clone(), key, data)))
                    }
                },
            )
            .collect();
        let items = extracted?;
        let mut unique_blobs: HashMap<&str, &[u8]> = HashMap::new();
        for item in items.iter().flatten() {
            unique_blobs.entry(item.1.as_str()).or_insert(item.2.as_slice());
        }
        let unique_vec: Vec<(&str, &[u8])> = unique_blobs.into_iter().collect();
        unique_vec.par_iter().try_for_each(|(key, data)| -> Result<()> {
            let p = self.base.join("storage").join(key);
            if !matches!(fs::read(&p), Ok(existing) if existing == *data) {
                atomic(&p, data)?;
            }
            Ok(())
        })?;
        let mut changes = Files::new();
        for item in items.into_iter().flatten() {
            changes.insert(item.0, json!(item.1));
        }
        Ok(changes)
    }
    pub fn apply(
        &mut self,
        enable: bool,
        changes: Files,
        approved: Files,
        configs: Files,
    ) -> Result<()> {
        // Keep bulk installs serial. Ordinary toggles and profile switches
        // can overlap planning with verification, but a slow plan must not
        // reuse a check that already finished before the plan was ready.
        use std::sync::atomic::{AtomicBool, Ordering};
        let overlap = changes.is_empty() && approved.is_empty() && configs.is_empty();
        let ready = AtomicBool::new(false);
        let prepare = || {
            let plan = self.prepare_apply(enable, changes, &approved, configs);
            ready.store(true, Ordering::Release);
            plan
        };
        let (planned, verified) = if overlap {
            rayon::join(prepare, || {
                let result = verify::guard(&self.game);
                (result.is_err() || ready.load(Ordering::Acquire)).then_some(result)
            })
        } else {
            (prepare(), None)
        };
        let (wanted, changes, observed, known_blobs) = planned?;
        self.s["owned"] = V::Object(wanted);
        match verified {
            Some(result) => {
                result?;
                self.commit_verified(changes, observed, approved, &known_blobs)
            }
            None => {
                verify::guard(&self.game)?;
                self.commit_verified(changes, observed, approved, &known_blobs)
            }
        }
    }

    fn prepare_apply(
        &self,
        enable: bool,
        mut changes: Files,
        approved: &Files,
        configs: Files,
    ) -> Result<(Files, Files, Files, HashSet<String>)> {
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
        let mut known_blobs: HashSet<String> = observed
            .values()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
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
            let key = self.blob(&SWITCH.replace(&b, b"enabled = true".as_slice()))?;
            if let Some(s) = key.as_str() {
                known_blobs.insert(s.to_owned());
            }
            changes.insert(n.into(), key);
        }
        observed.extend(configs);
        Ok((wanted, changes, observed, known_blobs))
    }
}
