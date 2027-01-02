use super::*;
use api::VERSION;
use std::{
    net::{IpAddr, ToSocketAddrs},
    time::Duration,
};
const MANAGER: &str = "muhammad-sarosh/BeastManager";

fn public(ip: IpAddr) -> bool {
    if ip.is_multicast() || ip.is_loopback() || ip.is_unspecified() {
        return false;
    }
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !v.is_private()
                && !v.is_link_local()
                && !v.is_documentation()
                && !matches!(
                    (a, b, c),
                    (0 | 240..=255, _, _)
                        | (100, 64..=127, _)
                        | (192, 0, 0)
                        | (192, 88, 99)
                        | (198, 18 | 19, _)
                )
        }
        IpAddr::V6(v) => {
            if let Some(a) = v.to_ipv4_mapped() {
                return public(a.into());
            }
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && !matches!(
                    (a, b),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0xfff)
                )
        }
    }
}
pub fn fetch(url: &str, limit: u64, shared: bool, nexus: bool) -> Result<Vec<u8>> {
    download(url, limit, shared, nexus, None)
}
pub fn download(
    url: &str,
    limit: u64,
    shared: bool,
    nexus: bool,
    progress: Option<fn(u8)>,
) -> Result<Vec<u8>> {
    let mut url = https(url)?;
    for _ in 0..=10 {
        let mut builder = reqwest::blocking::Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(if progress.is_some() {
                30
            } else {
                15
            }))
            .user_agent(format!("BeastManager/{VERSION}"))
            .redirect(reqwest::redirect::Policy::none());
        if shared {
            let host = url
                .host_str()
                .context("Missing host")?
                .trim_matches(['[', ']']);
            let addresses = (host, url.port_or_known_default().unwrap_or(443))
                .to_socket_addrs()?
                .collect::<Vec<_>>();
            ensure!(
                !addresses.is_empty() && addresses.iter().all(|s| public(s.ip())),
                "Non-public download address"
            );
            builder = builder.no_proxy().resolve_to_addrs(host, &addresses);
        }
        // Reuse TLS sessions for ordinary checks. Shared URLs must retain
        // their per-hop DNS pinning, and downloads use a longer timeout.
        static CHECKS: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
        let client = if shared || nexus || progress.is_some() {
            builder.build()?
        } else if let Some(client) = CHECKS.get() {
            client.clone()
        } else {
            let client = builder.build()?;
            CHECKS.get_or_init(|| client).clone()
        };
        let mut request = client.get(url.clone());
        if nexus {
            ensure!(
                url.host_str() == Some("api.nexusmods.com"),
                "Unexpected Nexus redirect"
            );
            let key = std::env::var("NEXUS_API_KEY")
                .ok()
                .filter(|k| !k.is_empty())
                .context("Set NEXUS_API_KEY for version checks or visit the mod page")?;
            request = request
                .header("apikey", key)
                .header("Application-Name", "Chained Beasts Mod Manager")
                .header("Application-Version", VERSION);
        }
        let response = request.send()?.error_for_status()?;
        if response.status().is_redirection() {
            ensure!(!nexus, "Unexpected Nexus redirect");
            let next = response
                .headers()
                .get("location")
                .context("Missing redirect location")?
                .to_str()?;
            ensure!(!next.contains('\\'), "A public HTTPS URL is required");
            url = https(url.join(next)?.as_str())?;
            continue;
        }
        let mut bytes = Vec::new();
        // The blocking Response implements Read with a timeout per read.
        let mut input = response.take(limit + 1);
        if let Some(report) = progress {
            let mut buffer = vec![0; 512 * 1024];
            loop {
                let n = input.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..n]);
                report((bytes.len() as u64 * 100 / limit).min(100) as u8);
            }
        } else {
            input.read_to_end(&mut bytes)?;
        }
        ensure!(bytes.len() as u64 <= limit, "Download too large");
        return Ok(bytes);
    }
    bail!("Too many redirects")
}

pub fn version(v: &str) -> Result<Vec<(usize, String)>> {
    ensure!(VER.is_match(v), "Use a three-part version");
    Ok(v.split('.')
        .map(|s| {
            let digits = s.trim_start_matches('0');
            (digits.len(), digits.into())
        })
        .collect())
}
fn info(url: &str, shared: bool) -> Result<V> {
    Ok(serde_json::from_slice(&fetch(
        url, 2_000_000, shared, false,
    )?)?)
}
fn tag(data: &V) -> &str {
    let value = txt(&data["tag_name"]);
    value.strip_prefix('v').unwrap_or(value)
}
fn artifact(v: &str) -> String {
    format!(
        "BeastManager-{v}-{}",
        if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
            "Linux-x86_64.AppImage"
        } else {
            "Windows.zip"
        }
    )
}
fn github_latest(repo: &str, template: Option<&str>) -> Result<V> {
    let api = format!("https://api.github.com/repos/{repo}/releases/latest");
    match info(&api, false) {
        Err(e)
            if matches!(
                e.downcast_ref::<reqwest::Error>()
                    .and_then(|e| e.status())
                    .map(|s| s.as_u16()),
                Some(403 | 429)
            ) =>
        {
            web_latest(repo, template)
                .context("GitHub API limited and public release lookup failed")
        }
        result => result,
    }
}

// Use GitHub's stable-release redirect, never the first tag (which may be a prerelease).
fn web_latest(repo: &str, template: Option<&str>) -> Result<V> {
    let base = format!("https://github.com/{repo}/releases");
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(15))
        .user_agent(format!("BeastManager/{VERSION}"))
        .build()?;
    let page = client
        .head(format!("{base}/latest"))
        .send()?
        .error_for_status()?;
    let release = page
        .url()
        .as_str()
        .strip_prefix(&format!("{base}/tag/"))
        .context("Unexpected GitHub release redirect")?;
    let v = release.strip_prefix('v').unwrap_or(release);
    version(v)?;
    if template.is_none() && version(v)? <= version(VERSION)? {
        return Ok(json!({"tag_name":release}));
    }
    let name = template
        .map(|s| s.replace("{version}", v))
        .unwrap_or_else(|| artifact(v));
    ensure!(!name.contains(['/', '\\']), "Invalid release asset");
    let mut url = url::Url::parse(&format!("{base}/download/{release}"))?;
    url.path_segments_mut().unwrap().push(&name);
    let html = fetch(
        &format!("{base}/expanded_assets/{release}"),
        2_000_000,
        false,
        false,
    )?;
    let digest = asset_digest(std::str::from_utf8(&html)?, url.path())?;
    let mut asset = json!({"name":name,"browser_download_url":url.as_str(),"digest":digest});
    if template.is_none() {
        let response = client.head(url).send()?.error_for_status()?;
        asset["size"] = json!(
            response
                .headers()
                .get(reqwest::header::CONTENT_LENGTH)
                .context("Missing manager download size")?
                .to_str()?
                .parse::<u64>()?
        );
    }
    Ok(json!({"tag_name":release,"assets":[asset]}))
}

fn asset_digest<'a>(html: &'a str, path: &str) -> Result<&'a str> {
    // Scope the digest to the matching asset. Fail closed if GitHub changes its markup.
    let link = format!("href=\"{path}\"");
    let row = html
        .split("</li>")
        .find(|row| row.contains(&link))
        .context("Matching GitHub release asset unavailable")?;
    static DIGEST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r">(sha256:[0-9a-f]{64})<").unwrap());
    Ok(DIGEST
        .captures(row)
        .context("Missing GitHub release checksum")?
        .get(1)
        .unwrap()
        .as_str())
}

pub fn manager_release() -> Result<Option<V>> {
    let data = github_latest(MANAGER, None)?;
    let v = tag(&data);
    if data["draft"] == true || data["prerelease"] == true || version(v)? <= version(VERSION)? {
        return Ok(None);
    }
    let name = artifact(v);
    let a = arr(&data["assets"])?
        .iter()
        .find(|a| a["name"] == name)
        .context("The latest release has no compatible download yet")?;
    Ok(Some(json!({"asset":a,"version":v,"tag":data["tag_name"]})))
}
pub fn release(id: &str, u: &V, exact: Option<&str>) -> Result<V> {
    homepage(u)?;
    let provider = txt(&u["provider"]);
    let shared = exact.is_some();
    let (v, url, digest) = match provider {
        "custom" => {
            let data: V =
                serde_json::from_slice(&fetch(txt(&u["url"]), 1_000_000, shared, false)?)?;
            let d = txt(&data["sha256"]).to_ascii_lowercase();
            ensure!(
                d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()),
                "Invalid SHA-256"
            );
            (
                txt(&data["version"]).to_owned(),
                data["download"].clone(),
                json!(format!("sha256:{d}")),
            )
        }
        "nexus" => {
            ensure!(!shared, "Nexus requires a manual download");
            let url = format!(
                "https://api.nexusmods.com/v1/games/{}/mods/{}.json",
                txt(&u["game"]),
                u["modId"]
            );
            let data: V = serde_json::from_slice(&fetch(&url, 2_000_000, false, true)?)?;
            (txt(&data["version"]).into(), V::Null, V::Null)
        }
        "github" | "gitlab" => {
            let github = provider == "github";
            let repo = txt(&u["repository"]);
            let base = if github {
                format!("https://api.github.com/repos/{repo}/releases/")
            } else {
                format!(
                    "https://gitlab.com/api/v4/projects/{}/releases/",
                    repo.replace('/', "%2F")
                )
            };
            let latest = if github { "latest" } else { "permalink/latest" };
            let data = if let Some(v) = exact {
                let prefix = if github { "tags/" } else { "" };
                let mut found = None;
                let mut failure = None;
                for selector in [
                    format!("{prefix}v{v}"),
                    format!("{prefix}{v}"),
                    latest.into(),
                ] {
                    match info(&format!("{base}{selector}"), true) {
                        Ok(data) if tag(&data) == v && data["draft"] != true => {
                            found = Some(data);
                            break;
                        }
                        Ok(_) => {}
                        Err(err) => {
                            let status = err
                                .downcast_ref::<reqwest::Error>()
                                .and_then(|e| e.status());
                            if github && matches!(status.map(|s| s.as_u16()), Some(403 | 429)) {
                                return Err(err.context("GitHub API access limited"));
                            }
                            failure = Some(err);
                        }
                    }
                }
                found.ok_or_else(|| {
                    failure.unwrap_or_else(|| anyhow::anyhow!("Exact release unavailable"))
                })?
            } else {
                if github {
                    github_latest(repo, Some(txt(&u["asset"])))?
                } else {
                    info(&(base + latest), false)?
                }
            };
            let v = tag(&data);
            let name = txt(&u["asset"]).replace("{version}", v);
            let assets = if github {
                &data["assets"]
            } else {
                &data["assets"]["links"]
            };
            let a = arr(assets)?
                .iter()
                .find(|a| a["name"] == name)
                .with_context(|| format!("No matching asset {name}"))?;
            let url = ["browser_download_url", "direct_asset_url", "url"]
                .iter()
                .map(|key| &a[key])
                .find(|v| !txt(v).is_empty())
                .context("Missing URL")?;
            (v.to_string(), url.clone(), a["digest"].clone())
        }
        _ => bail!("No download source"),
    };
    if let Some(wanted) = exact {
        ensure!(v == wanted, "Feed does not offer this version");
    }
    if provider != "nexus" {
        https(txt(&url))?;
    }
    version(&v)?;
    Ok(json!({"id":id,"source":u,"version":v,"url":url,"digest":digest}))
}
// Only a fingerprinted profile may bypass rate-limited GitHub metadata.
// The caller checks the complete plugin fingerprint before staging these bytes.
pub fn shared_package(id: &str, source: &V, version: &str, fingerprinted: bool) -> Result<Vec<u8>> {
    let error = match release(id, source, Some(version)) {
        Ok(r) => return retrieve(&r, true),
        Err(e) => e,
    };
    let status = error
        .downcast_ref::<reqwest::Error>()
        .and_then(|e| e.status());
    if !fingerprinted
        || source["provider"] != "github"
        || !matches!(status.map(|s| s.as_u16()), Some(403 | 429))
    {
        return Err(error);
    }
    let repo = txt(&source["repository"]);
    let asset = txt(&source["asset"]).replace("{version}", version);
    ensure!(
        repo.split('/').count() == 2 && !asset.contains(['/', '\\']),
        "Invalid GitHub asset"
    );
    for tag in [format!("v{version}"), version.to_owned()] {
        let mut url = url::Url::parse("https://github.com")?;
        url.path_segments_mut()
            .unwrap()
            .extend(repo.split('/'))
            .extend(["releases", "download", &tag, &asset]);
        let r = json!({"id":id,"source":source,"version":version,"url":url.as_str()});
        match retrieve(&r, true) {
            Err(e)
                if tag.starts_with('v')
                    && e.downcast_ref::<reqwest::Error>().and_then(|e| e.status())
                        == Some(reqwest::StatusCode::NOT_FOUND) =>
            {
                continue;
            }
            result => return result.context("GitHub API limited, direct release download failed"),
        }
    }
    Err(error)
}
pub fn retrieve(r: &V, shared: bool) -> Result<Vec<u8>> {
    let bytes = fetch(txt(&r["url"]), 160_000_000, shared, false)?;
    if !r["digest"].is_null() {
        ensure!(
            r["digest"] == format!("sha256:{}", sha(&bytes)),
            "Release checksum mismatch"
        );
    }
    let package = Package::expected(&bytes, txt(&r["id"]), txt(&r["version"]))?;
    ensure!(
        package.meta["updates"] == r["source"],
        "Source changed. Review the new ZIP manually."
    );
    Ok(bytes)
}
pub fn check(m: &Manager) -> Result<V> {
    let mut errors = vec![];
    let mut releases = Files::new();
    let manager = manager_release().unwrap_or_else(|e| {
        errors.push(format!("BeastManager — {e}"));
        None
    });
    for (k, item) in obj(&m.s["mods"])? {
        if item["updates"].is_null() {
            continue;
        }
        let result = (|| -> Result<()> {
            let mut r = release(k, &item["updates"], None)?;
            if version(txt(&r["version"]))? > version(txt(&item["version"]))? {
                r["previous"] = item["version"].clone();
                releases.insert(k.clone(), r);
            }
            Ok(())
        })();
        if let Err(e) = result {
            errors.push(format!("{} — {e}", txt(&item["name"])));
        }
    }
    Ok(json!({"updates":releases,"errors":errors,"manager":manager}))
}

#[test]
fn checksum_stays_with_its_asset() {
    let digest = format!("sha256:{}", "a".repeat(64));
    let html = format!(
        r#"<li><a href="/first"></a><span>{digest}</span></li><li><a href="/second"></a></li>"#
    );
    assert_eq!(asset_digest(&html, "/first").unwrap(), digest);
    assert!(asset_digest(&html, "/second").is_err());
    assert!(asset_digest(&html, "/missing").is_err());
}

#[test]
#[ignore = "live GitHub public release endpoints"]
fn public_release_checks() -> Result<()> {
    for (repo, template) in [
        (MANAGER, None),
        (
            "muhammad-sarosh/Chained-Beasts-Presets",
            Some("ChainedBeasts-Presets-{version}.zip"),
        ),
        (
            "muhammad-sarosh/Chained-Beasts-Better-Eagle",
            Some("BetterEagle-{version}.zip"),
        ),
        (
            "muhammad-sarosh/Chained-Beasts-Couch-Online",
            Some("CouchOnline-{version}.zip"),
        ),
    ] {
        let data = web_latest(repo, template).with_context(|| repo)?;
        println!("{repo} {}", tag(&data));
        if template.is_some() {
            let asset = &data["assets"][0];
            let bytes = fetch(
                txt(&asset["browser_download_url"]),
                160_000_000,
                false,
                false,
            )?;
            assert_eq!(asset["digest"], format!("sha256:{}", sha(&bytes)));
        }
    }
    Ok(())
}
