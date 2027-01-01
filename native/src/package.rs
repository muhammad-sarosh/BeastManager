use super::*;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const PL: &str = "BepInEx/plugins/";
pub const CONFIG: &str = "BepInEx/config/";
pub static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9.-]{0,70}$").unwrap());
pub static VER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\.\d+\.\d+$").unwrap());
pub fn safe(n: &str) -> Result<()> {
    static DEVICE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(con|prn|aux|nul|com\d|lpt\d)(\..*)?$").unwrap());
    for s in n.split('/') {
        let bytes = s.as_bytes();
        let valid_chars = if s.is_ascii() {
            bytes.len() <= 120
                && !matches!(bytes.last(), Some(b' ' | b'.'))
                && bytes.iter().all(|&b| {
                    b.is_ascii_alphanumeric()
                        || matches!(b, b'_' | b'.' | b' ' | b'+' | b'(' | b')' | b'-')
                })
        } else {
            s.chars().count() <= 120
                && !s.ends_with([' ', '.'])
                && s.chars()
                    .all(|c| c.is_alphanumeric() || "_. +()-".contains(c))
        };
        let maybe_device = bytes.len() >= 3
            && matches!(
                bytes[0],
                b'c' | b'C' | b'p' | b'P' | b'a' | b'A' | b'n' | b'N' | b'l' | b'L'
            );
        ensure!(
            !bytes.is_empty() && valid_chars && (!maybe_device || !DEVICE.is_match(s)),
            "Unsafe path {n}"
        );
    }
    Ok(())
}
pub fn https(url: &str) -> Result<url::Url> {
    let parsed = url::Url::parse(url)?;
    ensure!(
        parsed.scheme() == "https"
            && parsed.host().is_some()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && !url.contains('\\'),
        "A public HTTPS URL is required"
    );
    Ok(parsed)
}
pub fn homepage(u: &V) -> Result<String> {
    let repo = txt(&u["repository"]);
    Ok(match txt(&u["provider"]) {
        p @ ("github" | "gitlab") => {
            ensure!(
                repo.contains('/')
                    && repo.split('/').all(|s| !matches!(s, "" | "." | "..")
                        && s.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c))),
                "Invalid repository"
            );
            ensure!(txt(&u["asset"]).ends_with(".zip"), "Expected ZIP asset");
            format!("https://{p}.com/{repo}")
        }
        "custom" => {
            let link = txt(&u["url"]);
            https(link)?;
            link.into()
        }
        "nexus" => {
            let g = txt(&u["game"]);
            ensure!(
                !g.is_empty()
                    && g.bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
                    && u["modId"].as_u64().unwrap_or_default() > 0,
                "Invalid Nexus source"
            );
            format!("https://www.nexusmods.com/{g}/mods/{}", u["modId"])
        }
        _ if u.is_null() => String::new(),
        _ => bail!("Unsupported update provider"),
    })
}
fn validate(m: &V) -> Result<()> {
    ensure!(
        ["id", "version", "name", "scope"]
            .iter()
            .all(|k| m.get(k).is_some()),
        "mod.json needs id, version, name and scope"
    );
    ensure!(
        m["format"] == 1 && m["gameBuild"] == 27542405,
        "Requires format 1 for build 27542405"
    );
    ensure!(
        m["id"].is_string()
            && m["version"].is_string()
            && m.get("requires").is_none_or(V::is_object),
        "Invalid ID, version or dependencies"
    );
    ensure!(
        ID.is_match(txt(&m["id"]))
            && VER.is_match(txt(&m["version"]))
            && (1..=80).contains(&txt(&m["name"]).chars().count())
            && matches!(txt(&m["scope"]), "everyone" | "host" | "local"),
        "Invalid mod metadata"
    );
    if let Some(deps) = m["requires"].as_object() {
        for (k, v) in deps {
            ensure!(ID.is_match(k) && VER.is_match(txt(v)), "Invalid dependency");
        }
    }
    if let Some(configs) = m.get("configs") {
        let error = "Expected config filenames ending in .cfg";
        for value in configs.as_array().context(error)? {
            let n = value.as_str().context(error)?;
            safe(n)?;
            ensure!(n.ends_with(".cfg") && !n.contains('/'), "{error}");
        }
    }
    ensure!(
        m.get("description")
            .is_none_or(|v| v.is_string() && txt(v).chars().count() <= 300),
        "Invalid description"
    );
    Ok(())
}

pub type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;
pub fn archive(raw: &[u8]) -> Result<Archive<'_>> {
    checked_archive(raw, false)
}
// ZIP64 places the real uncompressed size at the front of field 0x0001
// when the 32-bit central-directory size is the sentinel.
fn uncompressed_size(size: u32, mut extra: &[u8]) -> Result<u64> {
    if size != u32::MAX {
        return Ok(size.into());
    }
    while let Some(head) = extra.get(..4) {
        let kind = u16::from_le_bytes(head[..2].try_into()?);
        let length = u16::from_le_bytes(head[2..4].try_into()?) as usize;
        let data = extra.get(4..4 + length).context("Invalid ZIP64 field")?;
        if kind == 1 {
            return Ok(u64::from_le_bytes(
                data.get(..8).context("Missing ZIP64 size")?.try_into()?,
            ));
        }
        extra = &extra[4 + length..];
    }
    bail!("Missing ZIP64 field")
}

pub fn checked_archive(raw: &[u8], package: bool) -> Result<Archive<'_>> {
    let z = ZipArchive::new(Cursor::new(raw))?;
    // zip indexes by filename, so count the original central-directory
    // records too. Never let a duplicate hide a manifest or plugin.
    let mut pos = z.central_directory_start() as usize;
    let mut count = 0;
    let mut directory_bytes = 0u64;
    let mut names = HashSet::new();
    while pos <= raw.len() && raw.get(pos..pos + 4) == Some(b"PK\x01\x02") {
        let h = raw.get(pos..pos + 46).context("Invalid ZIP directory")?;
        let word = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]) as usize;
        let name = raw
            .get(pos + 46..pos + 46 + word(28))
            .context("Invalid ZIP name")?;
        let size = u32::from_le_bytes(h[24..28].try_into()?);
        if !names.insert(name) {
            match name {
                b"mod.json" => bail!("Duplicate mod.json"),
                b"icon.png" => bail!("Duplicate icon.png"),
                _ => {}
            }
            let plugin = name.strip_prefix(b"Payload/").unwrap_or(name);
            ensure!(
                package && (!plugin.starts_with(PL.as_bytes()) || plugin.ends_with(b"/")),
                "Duplicate file"
            );
        }
        if package {
            let start = pos + 46 + word(28);
            let extra = raw
                .get(start..start + word(30))
                .context("Invalid ZIP directory")?;
            directory_bytes = directory_bytes.saturating_add(uncompressed_size(size, extra)?);
            ensure!(
                count < 5999 && directory_bytes < 600_000_000,
                "Package too large"
            );
        }
        pos += 46 + word(28) + word(30) + word(32);
        count += 1;
    }
    ensure!(names.len() == z.len(), "Invalid ZIP directory");
    Ok(z)
}
pub fn entry<R: Read + std::io::Seek>(
    z: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>> {
    let f = z.by_name(name)?;
    let size = f.size();
    ensure!(size <= limit, "Package too large");
    let mut bytes = Vec::new();
    // Reserve one extra byte for the bounded EOF/CRC check. Avoid reserving
    // arbitrarily large sizes from an untrusted central directory.
    bytes.try_reserve_exact((size.min(16 * 1024 * 1024) + 1) as usize)?;
    f.take(size + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == size, "Invalid ZIP entry size");
    Ok(bytes)
}
pub fn pack(files: Vec<(String, Vec<u8>)>, compress: bool) -> Result<Vec<u8>> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let options = if compress {
        SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(1))
    } else {
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)
    };
    for (name, b) in files {
        z.start_file(name, options)?;
        z.write_all(&b)?;
    }
    Ok(z.finish()?.into_inner())
}

pub struct Package {
    pub meta: V,
    pub files: Vec<(String, Vec<u8>)>,
    pub icon: Option<Vec<u8>>,
}
impl Package {
    pub fn expected(raw: &[u8], id: &str, version: &str) -> Result<Self> {
        let p = Self::unpack(raw)?;
        ensure!(
            p.meta["id"] == id && p.meta["version"] == version,
            "Unexpected package identity"
        );
        Ok(p)
    }
    pub fn unpack(raw: &[u8]) -> Result<Self> {
        let mut z = checked_archive(raw, true)?;
        ensure!(z.len() < 6000, "Package too large");
        let size = 600_000_000u64;
        let mut seen = HashSet::new();
        let mut files = Vec::new();
        for name in z.file_names().map(str::to_owned).collect::<Vec<_>>() {
            let n = name.strip_prefix("Payload/").unwrap_or(&name);
            if !n.starts_with(PL) || n.ends_with('/') {
                continue;
            }
            safe(n)?;
            ensure!(seen.insert(n.to_lowercase()), "Duplicate file");
            files.push((n.to_string(), entry(&mut z, &name, size)?));
        }
        ensure!(
            seen.iter().any(|n| n.ends_with(".dll")),
            "No plugin DLL under {PL}"
        );
        ensure!(
            z.index_for_name("mod.json").is_some(),
            "A root mod.json is required"
        );
        let mut m: V = serde_json::from_slice(&entry(&mut z, "mod.json", size)?)?;
        validate(&m)?;
        if homepage(&m["updates"]).is_err() {
            m.as_object_mut().unwrap().shift_remove("updates");
        }
        m.as_object_mut().unwrap().shift_remove("iconHash");
        let icon = if z.index_for_name("icon.png").is_some() {
            ensure!(
                z.by_name("icon.png")?.size() <= 2_000_000,
                "Invalid or oversized PNG"
            );
            let b = entry(&mut z, "icon.png", 2_000_000)?;
            ensure!(
                b.len() <= 2_000_000
                    && b.starts_with(b"\x89PNG\r\n\x1a\n")
                    && b.len() >= 24
                    && [16, 20].into_iter().all(|i| (1..=1024)
                        .contains(&u32::from_be_bytes(b[i..i + 4].try_into().unwrap()))),
                "Invalid or oversized PNG"
            );
            m["iconHash"] = json!(sha(&b));
            Some(b)
        } else {
            None
        };
        Ok(Self {
            meta: m,
            files,
            icon,
        })
    }
}

#[test]
fn zip64_sizes() {
    let mut extra = vec![2, 0, 1, 0, 99, 1, 0, 8, 0];
    extra.extend_from_slice(&12345u64.to_le_bytes());
    assert_eq!(uncompressed_size(u32::MAX, &extra).unwrap(), 12345);
    assert!(uncompressed_size(u32::MAX, &extra[..13]).is_err());
    assert_eq!(uncompressed_size(42, &[]).unwrap(), 42);
}
