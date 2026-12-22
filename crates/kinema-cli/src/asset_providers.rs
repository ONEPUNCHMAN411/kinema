//! `kin assets search|pull|doctor` for pictures and models: Poly Haven (CC0 HDRIs, textures and
//! models), Sketchfab (models under CC BY or CC0, and never a model its owner tagged NoAI) and NASA
//! images (public domain, with the logos and insignia caveat named in the output).
//!
//! The shape follows `audio_source.rs`: a search returns candidates with their licence verdict, a
//! pull refuses what the policy refuses, every request goes through the net governor, and the file
//! is recorded with `kin asset add` (the same code path a local file takes). A pull also writes a
//! `source.json` beside the file. A Sketchfab token is read from the environment or the token file,
//! sent only as an Authorization header, and never printed, stored or put in an error.

use super::*;

const UA: &str = concat!("Kinema/", env!("CARGO_PKG_VERSION"));
const DOC: &str = "docs/AUDIO-SOURCING.md";
const RESOLUTIONS: [&str; 4] = ["1k", "2k", "4k", "8k"];
const SKETCHFAB_TOKEN_MISSING: &str =
    "no Sketchfab token found (set SKETCHFAB_TOKEN or create ~/.kinema/sketchfab-token.txt)";
const SEARCH_USAGE: &str = "kin assets search --provider polyhaven|sketchfab|nasa --kind hdri|texture|model|image --query <q> [--limit n] [--min-tris n] [--max-tris n]";
const PULL_USAGE: &str = "kin assets pull <provider>:<id> --project <dir> [--res 1k|2k|4k|8k] [--format glb|gltf|hdr|exr|jpg|png]";

/// Named by this path and absent: a licence cannot be cleared by a machine.
pub(crate) const PROVIDER_NOT_MEASURED: [&str; 3] = [
    "whether the uploader or photographer owns the rights they claim",
    "fit between the asset and the scene it sits in",
    "NASA logos, insignia and emblems are not covered by the public-domain licence",
];

/// One item a provider returned, with the licence verdict this build gives it.
#[derive(Clone)]
pub(crate) struct Found {
    provider: &'static str,
    id: String,
    kind: &'static str,
    title: String,
    author: String,
    spdx: String,
    source_url: String,
    tris: Option<u64>,
    /// (refusal code, reason). `None` means the item is accepted.
    refused: Option<(&'static str, String)>,
    thumbnail: String,
}

impl Found {
    fn key(&self) -> String {
        format!("{}:{}", self.provider, self.id)
    }

    fn accepted(&self) -> bool {
        self.refused.is_none()
    }

    fn to_json(&self) -> Value {
        json!({
            "key": self.key(),
            "provider": self.provider,
            "id": self.id,
            "kind": self.kind,
            "title": self.title,
            "author": self.author,
            "spdx": self.spdx,
            "accepted": self.accepted(),
            "refusal_code": self.refused.as_ref().map(|r| r.0),
            "refused_because": self.refused.as_ref().map(|r| r.1.clone()),
            "source_url": self.source_url,
            "tris": self.tris,
            "thumbnail": self.thumbnail,
        })
    }
}

/// What a pull produced on disk, before it is recorded as an asset.
struct Pulled {
    provider: &'static str,
    id: String,
    kind: &'static str,
    spdx: String,
    author: String,
    source_url: String,
    main: PathBuf,
    files: Vec<PathBuf>,
    extra: Value,
}

/// One file a pull will fetch: where it comes from and its path under the asset folder.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Download {
    pub url: String,
    pub name: String,
}

fn fail(code: &'static str, message: String, hint: &str) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": code,
            "message": message,
            "hint": hint,
            "fix_op": null,
            "doc": DOC,
        }
    })
}

fn unknown_provider(name: &str) -> Value {
    fail(
        "asset-unknown-provider",
        format!("no provider `{name}`"),
        "providers: polyhaven, sketchfab, nasa; `kin assets doctor` lists them",
    )
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Percent-encode a query value. Unreserved characters pass; everything else is escaped.
fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Ids become path segments and URL segments, so they are kept to a safe alphabet.
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 120
        && !id.starts_with('.')
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// A relative path inside an asset folder: no absolute, drive or parent parts.
fn safe_rel(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains("..")
        && !name.contains(':')
        && !name.contains('\\')
}

fn asset_dir(project: &str, provider: &str, id: &str) -> PathBuf {
    PathBuf::from(project).join("assets").join(provider).join(id)
}

fn href_name(href: &str) -> &str {
    let bare = href.split('?').next().unwrap_or(href);
    bare.rsplit('/').next().unwrap_or("")
}

fn ext_of(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty())
}

// ---------------------------------------------------------------- tokens

/// The Sketchfab token, from the environment first, else the file. Pure so tests pass their own
/// environment and home; nothing here logs the value.
pub(crate) fn sketchfab_token_from(env: Option<&str>, home: Option<&Path>) -> Option<String> {
    if let Some(t) = env.map(str::trim).filter(|t| !t.is_empty()) {
        return Some(t.to_string());
    }
    let file = home?.join(".kinema").join("sketchfab-token.txt");
    let raw = fs::read_to_string(file).ok()?;
    let t = raw.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub(crate) fn sketchfab_token() -> Option<String> {
    let env = std::env::var("SKETCHFAB_TOKEN").ok();
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    sketchfab_token_from(env.as_deref(), home.as_deref())
}

/// Replace the secret wherever it appears in a result. A last line of defence: the token is only
/// ever handed to curl as a header, and this keeps it out of anything that is printed.
fn redact(v: Value, secret: Option<&str>) -> Value {
    let Some(s) = secret.filter(|s| !s.is_empty()) else {
        return v;
    };
    fn walk(v: Value, s: &str) -> Value {
        match v {
            Value::String(x) => Value::String(x.replace(s, "[redacted]")),
            Value::Array(a) => Value::Array(a.into_iter().map(|x| walk(x, s)).collect()),
            Value::Object(m) => Value::Object(
                m.into_iter()
                    .map(|(k, x)| (k.replace(s, "[redacted]"), walk(x, s)))
                    .collect(),
            ),
            other => other,
        }
    }
    walk(v, s)
}

fn redact_result(r: R, secret: Option<&str>) -> R {
    match r {
        Ok(v) => Ok(redact(v, secret)),
        Err(v) => Err(redact(v, secret)),
    }
}

// ---------------------------------------------------------------- network

/// Every request reserves a slot with the governor first, under the host it goes to.
fn polite(argv: &[String], host: &str) -> Result<(), Value> {
    let governor = kinema_net::Governor::new(net_root(argv));
    let budget = kinema_net::Budget::per_minute(30.0, 5.0).map_err(net_err)?;
    let lease = governor
        .reserve(host, budget, kinema_net::now_ms(), 60_000)
        .map_err(net_err)?;
    if lease.waited_ms > 0 {
        std::thread::sleep(Duration::from_millis(lease.waited_ms as u64));
    }
    Ok(())
}

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest)
}

/// curl, as the audio path uses it. `KINEMA_CURL` names another binary.
fn curl(url: &str, headers: &[(&str, &str)], max_time: &str) -> std::process::Command {
    let bin = std::env::var("KINEMA_CURL").unwrap_or_else(|_| "curl".to_string());
    let mut cmd = std::process::Command::new(bin);
    cmd.args(["-sS", "-L", "--fail", "--max-time", max_time, "-A", UA]);
    for (name, value) in headers {
        cmd.arg("-H").arg(format!("{name}: {value}"));
    }
    cmd.arg(url);
    cmd
}

fn no_curl(e: std::io::Error) -> Value {
    fail(
        "asset-no-curl",
        format!("cannot run curl: {e}"),
        "curl ships with Windows 10 and later; set KINEMA_CURL to its full path if it is not on PATH",
    )
}

fn net_fail(url: &str, out: &std::process::Output) -> Value {
    let mut e = fail(
        "asset-fetch-failed",
        format!(
            "request exited {}: {}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        "a 429 means the host is rate limiting: wait and try again; on Sketchfab a 401 or 403 means the token was refused",
    );
    e["error"]["url"] = json!(url);
    e
}

fn fetch_bytes(argv: &[String], url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>, Value> {
    polite(argv, host_of(url))?;
    let out = curl(url, headers, "60").output().map_err(no_curl)?;
    if !out.status.success() {
        return Err(net_fail(url, &out));
    }
    Ok(out.stdout)
}

fn fetch_json(argv: &[String], url: &str, headers: &[(&str, &str)]) -> Result<Value, Value> {
    let bytes = fetch_bytes(argv, url, headers)?;
    serde_json::from_slice(&bytes).map_err(|e| {
        fail(
            "asset-bad-response",
            format!("{url} did not answer JSON: {e}"),
            "the provider may be down; try again later",
        )
    })
}

fn fetch_to(argv: &[String], url: &str, headers: &[(&str, &str)], path: &Path) -> Result<u64, Value> {
    polite(argv, host_of(url))?;
    let mut cmd = curl(url, headers, "900");
    cmd.arg("-o").arg(path);
    let out = cmd.output().map_err(no_curl)?;
    if !out.status.success() {
        return Err(net_fail(url, &out));
    }
    fs::metadata(path)
        .map(|m| m.len())
        .map_err(|e| io_err(path, &e))
}

// ---------------------------------------------------------------- Poly Haven

pub(crate) fn polyhaven_list_url(kind: &str) -> Option<String> {
    let t = match kind {
        "hdri" => "hdris",
        "texture" => "textures",
        "model" => "models",
        _ => return None,
    };
    Some(format!("https://api.polyhaven.com/assets?t={t}"))
}

/// Items whose id, name, tags or categories match any query word, the best matches first.
pub(crate) fn polyhaven_candidates(
    listing: &Value,
    kind: &'static str,
    query: &str,
    limit: usize,
) -> Vec<Found> {
    let Some(map) = listing.as_object() else {
        return Vec::new();
    };
    let words: Vec<String> = query
        .to_ascii_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut hits: Vec<(usize, u64, Found)> = Vec::new();
    for (id, v) in map {
        let title = v
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_string();
        let mut hay = format!("{id} {title}").to_ascii_lowercase();
        for t in strings(v.get("tags")).into_iter().chain(strings(v.get("categories"))) {
            hay.push(' ');
            hay.push_str(&t.to_ascii_lowercase());
        }
        let matched = words.iter().filter(|w| hay.contains(w.as_str())).count();
        if matched == 0 {
            continue;
        }
        let authors: Vec<String> = v
            .get("authors")
            .and_then(Value::as_object)
            .map(|a| a.keys().cloned().collect())
            .unwrap_or_default();
        let downloads = v.get("download_count").and_then(Value::as_u64).unwrap_or(0);
        hits.push((
            matched,
            downloads,
            Found {
                provider: "polyhaven",
                id: id.clone(),
                kind,
                title,
                author: if authors.is_empty() {
                    "Poly Haven".to_string()
                } else {
                    authors.join(", ")
                },
                spdx: "CC0-1.0".to_string(),
                source_url: format!("https://polyhaven.com/a/{id}"),
                tris: None,
                refused: None,
                thumbnail: String::new(),
            },
        ));
    }
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(a.2.id.cmp(&b.2.id))
    });
    hits.into_iter().take(limit).map(|h| h.2).collect()
}

fn polyhaven_formats(kind: &str) -> &'static [&'static str] {
    match kind {
        "hdri" => &["hdr", "exr"],
        "texture" => &["jpg", "png"],
        _ => &["gltf", "glb"],
    }
}

/// The other maps of a scanned material and the names they get: what makes it look real under a light.
const TEXTURE_MAPS: [(&str, &str); 5] = [("nor_gl", "normal"), ("Rough", "roughness"), ("Displacement", "height"), ("Metal", "metal"), ("AO", "ao")];

/// The files for one asset at one resolution and format. A texture pulls its colour and every map it has;
/// a model pulls its main file and every file it includes, so the scene still loads.
pub(crate) fn polyhaven_pick(
    files: &Value,
    id: &str,
    kind: &str,
    res: &str,
    format: &str,
) -> Result<Vec<Download>, Value> {
    let top = match kind {
        "hdri" => "hdri",
        "texture" => "Diffuse",
        _ => "gltf",
    };
    let Some(node) = files.get(top).and_then(|t| t.get(res)).and_then(|r| r.get(format)) else {
        let offered: Vec<String> = files
            .get(top)
            .and_then(|t| t.get(res))
            .and_then(Value::as_object)
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        return Err(fail(
            "asset-format-unavailable",
            format!("Poly Haven has no {format} at {res} for `{id}`"),
            &format!(
                "offered at {res}: {}",
                if offered.is_empty() {
                    "none".to_string()
                } else {
                    offered.join(", ")
                }
            ),
        ));
    };
    let url = node
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let main_name = match kind {
        "texture" => format!("{id}_diffuse.{format}"),
        _ => format!("{id}.{format}"),
    };
    let mut out = vec![Download {
        url,
        name: main_name,
    }];
    if kind == "texture" {
        for (key, name) in TEXTURE_MAPS {
            let Some(at) = files.get(key).and_then(|t| t.get(res)) else { continue };
            let Some((ext, u)) = [format, "jpg", "png"].iter().find_map(|f| at.get(f).and_then(|n| n.get("url")).and_then(Value::as_str).map(|u| (*f, u))) else { continue };
            out.push(Download { url: u.to_string(), name: format!("{id}_{name}.{ext}") });
        }
    }
    if kind == "model" {
        if let Some(include) = node.get("include").and_then(Value::as_object) {
            for (path, info) in include {
                if !safe_rel(path) {
                    return Err(fail(
                        "asset-bad-path",
                        format!("Poly Haven lists an unsafe include path `{path}`"),
                        "refusing to write outside the asset folder",
                    ));
                }
                let u = info.get("url").and_then(Value::as_str).unwrap_or_default();
                out.push(Download {
                    url: u.to_string(),
                    name: path.clone(),
                });
            }
        }
    }
    Ok(out)
}

/// Maps a texture also has at this resolution, named but not downloaded.
pub(crate) fn polyhaven_other_maps(files: &Value, res: &str) -> Vec<String> {
    files
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, v)| {
                    k.as_str() != "Diffuse"
                        && !TEXTURE_MAPS.iter().any(|(m, _)| m == k)
                        && v.get(res)
                            .map(|r| r.get("jpg").is_some() || r.get("png").is_some())
                            .unwrap_or(false)
                })
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------- Sketchfab

/// One search per accepted licence: the search API filters on `license=<slug>` (US spelling) and
/// takes one slug per request. Results are merged, and every item is still checked by its label.
pub(crate) fn sketchfab_search_url(query: &str, count: usize, licence: &str) -> String {
    format!(
        "https://api.sketchfab.com/v3/search?type=models&q={}&downloadable=true&license={}&count={}",
        pct(query),
        licence,
        count.min(24)
    )
}

/// CC0 and CC BY only. Anything else, or no licence at all, is refused with the reason.
///
/// Search results carry `{"uid", "label"}` (e.g. "CC Attribution",
/// "CC Attribution-NonCommercial-ShareAlike"); single-model responses may also carry a `slug`. The
/// label is read first and fails closed: any mention of a restriction refuses the item.
pub(crate) fn sketchfab_licence(license: Option<&Value>) -> Result<String, String> {
    let field = |k: &str| {
        license
            .and_then(|l| l.get(k))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
    };
    let refuse = |what: &str| {
        Err(format!(
            "licence `{what}` is not CC0 or CC BY; this build refuses NC, ND, SA, standard and editorial models"
        ))
    };
    if let Some(label) = field("label") {
        let squashed: String = label.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        for bad in ["noncommercial", "noderiv", "sharealike", "standard", "editorial", "nc", "nd", "sa"] {
            let word_hit = label
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|w| w == bad);
            if squashed.contains(bad) && (bad.len() > 2 || word_hit) {
                return refuse(&label);
            }
        }
        return match squashed.as_str() {
            "ccattribution" | "attribution" | "ccby" | "ccby40" => Ok("CC-BY-4.0".to_string()),
            "cc0" | "cc0publicdomain" | "publicdomain" | "cc0publicdomaindedication" => Ok("CC0-1.0".to_string()),
            _ => refuse(&label),
        };
    }
    match field("slug").as_deref() {
        Some("cc0") => Ok("CC0-1.0".to_string()),
        Some("by") | Some("cc-by") => Ok("CC-BY-4.0".to_string()),
        Some(other) => refuse(other),
        None => Err("the item carries no licence, so it cannot be cleared".to_string()),
    }
}

/// True when a tag says the owner has opted out of AI use: NoAI, no-ai, no AI, not for AI.
pub(crate) fn sketchfab_noai(item: &Value) -> bool {
    let Some(tags) = item.get("tags").and_then(Value::as_array) else {
        return false;
    };
    tags.iter().any(|t| {
        ["name", "slug"].iter().any(|k| {
            t.get(*k)
                .and_then(Value::as_str)
                .map(|s| {
                    let n: String = s
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .collect::<String>()
                        .to_ascii_lowercase();
                    n.contains("noai") || n.contains("notforai")
                })
                .unwrap_or(false)
        })
    })
}

pub(crate) fn sketchfab_found(item: &Value) -> Option<Found> {
    let uid = item.get("uid").and_then(Value::as_str)?.to_string();
    let title = item
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let user = item.get("user");
    let author = user
        .and_then(|u| u.get("displayName"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            user.and_then(|u| u.get("username"))
                .and_then(Value::as_str)
        })
        .unwrap_or("")
        .to_string();
    let source_url = item
        .get("viewerUrl")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://sketchfab.com/models/{uid}"));
    let tris = item.get("faceCount").and_then(Value::as_u64);
    let licence = sketchfab_licence(item.get("license"));
    let not_downloadable = item.get("isDownloadable").and_then(Value::as_bool) == Some(false);
    let (spdx, refused) = if sketchfab_noai(item) {
        (
            "unknown".to_string(),
            Some((
                "sketchfab-noai-refused",
                "tagged NoAI by its owner: this build will not search, pull or use it".to_string(),
            )),
        )
    } else if not_downloadable {
        (
            "unknown".to_string(),
            Some(("sketchfab-not-downloadable", "the owner has turned downloads off".to_string())),
        )
    } else {
        match licence {
            Ok(spdx) => (spdx, None),
            Err(why) => ("unknown".to_string(), Some(("sketchfab-licence-refused", why))),
        }
    };
    Some(Found {
        provider: "sketchfab",
        id: uid,
        kind: "model",
        title,
        author,
        spdx,
        source_url,
        tris,
        refused,
        thumbnail: String::new(),
    })
}

/// The gate a pull passes before any byte is fetched.
fn sketchfab_gate(found: &Found) -> Result<(), Value> {
    match &found.refused {
        None => Ok(()),
        Some((code, why)) => Err(json!({
            "ok": false,
            "error": {
                "code": code,
                "message": format!("`{}` is refused: {why}", found.title),
                "hint": "pick a CC0 or CC BY model that is not tagged NoAI",
                "fix_op": null,
                "doc": DOC,
                "item": found.to_json(),
            }
        })),
    }
}

pub(crate) fn sketchfab_candidates(
    body: &Value,
    limit: usize,
    min_tris: Option<u64>,
    max_tris: Option<u64>,
) -> Vec<Found> {
    let Some(items) = body.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(sketchfab_found)
        .filter(|f| match f.tris {
            Some(t) => {
                min_tris.is_none_or(|m| t >= m) && max_tris.is_none_or(|m| t <= m)
            }
            None => true,
        })
        .take(limit)
        .collect()
}

/// Prefer the glb; a gltf is only offered as a zip archive, which is unpacked before recording.
/// Returns (url, is_zip).
pub(crate) fn sketchfab_pick(download: &Value, format: &str) -> Result<(String, bool), Value> {
    let url_of = |key: &str| {
        download
            .get(key)
            .and_then(|g| g.get("url"))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    if format != "gltf" {
        if let Some(u) = url_of("glb") {
            return Ok((u, false));
        }
    }
    match url_of("gltf") {
        Some(u) => Ok((u, true)),
        None => Err(fail(
            "sketchfab-no-download",
            "Sketchfab offered no glb or gltf archive for this model".to_string(),
            "the owner may have turned downloads off; pick another model",
        )),
    }
}

fn extract_zip(zip: &Path, dir: &Path) -> Result<(), Value> {
    let out = std::process::Command::new("tar")
        .arg("-xf")
        .arg(zip)
        .arg("-C")
        .arg(dir)
        .output()
        .map_err(|e| {
            fail(
                "asset-extract-failed",
                format!("cannot run tar: {e}"),
                "Windows 10 and later ship tar.exe, which reads zip archives",
            )
        })?;
    if out.status.success() {
        Ok(())
    } else {
        Err(fail(
            "asset-extract-failed",
            format!(
                "tar could not unpack {}: {}",
                zip.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ),
            "unpack the archive by hand and pull the .gltf from it",
        ))
    }
}

fn find_gltf(dir: &Path) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: u32) -> Option<PathBuf> {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for p in &entries {
            let is_gltf = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("gltf"))
                .unwrap_or(false);
            if is_gltf {
                return Some(p.clone());
            }
        }
        if depth < 2 {
            for p in &entries {
                if p.is_dir() {
                    if let Some(found) = walk(p, depth + 1) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
    walk(dir, 0)
}

// ---------------------------------------------------------------- NASA

pub(crate) fn nasa_search_url(query: &str, limit: usize) -> String {
    format!(
        "https://images-api.nasa.gov/search?q={}&media_type=image&page_size={}",
        pct(query),
        limit
    )
}

pub(crate) fn nasa_found(item: &Value) -> Option<Found> {
    let data = item.get("data")?.as_array()?.first()?;
    let id = data.get("nasa_id")?.as_str()?.to_string();
    let text = |k: &str| {
        data.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let photographer = text("photographer");
    let center = text("center");
    let author = if !photographer.is_empty() {
        photographer
    } else if !center.is_empty() {
        center
    } else {
        "NASA".to_string()
    };
    let thumbnail = item
        .get("links")
        .and_then(Value::as_array)
        .and_then(|l| l.first())
        .and_then(|l| l.get("href"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Some(Found {
        provider: "nasa",
        source_url: format!("https://images.nasa.gov/details/{id}"),
        id,
        kind: "image",
        title: text("title"),
        author,
        spdx: "public-domain".to_string(),
        tris: None,
        refused: None,
        thumbnail,
    })
}

pub(crate) fn nasa_candidates(body: &Value, limit: usize) -> Vec<Found> {
    body.get("collection")
        .and_then(|c| c.get("items"))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(nasa_found).take(limit).collect())
        .unwrap_or_default()
}

/// The asset file at a size. 8k and 4k take the original; the others take a sized rendition.
pub(crate) fn nasa_pick(
    asset: &Value,
    id: &str,
    res: &str,
    format: Option<&str>,
) -> Result<Download, Value> {
    let suffix = match res {
        "8k" | "4k" => "orig",
        "2k" => "large",
        _ => "medium",
    };
    let hrefs: Vec<String> = asset
        .get("collection")
        .and_then(|c| c.get("items"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.get("href").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let marker = format!("~{suffix}.");
    let sized: Vec<&String> = hrefs
        .iter()
        .filter(|h| href_name(h).contains(&marker))
        .collect();
    let chosen = sized.iter().find(|h| {
        let ext = ext_of(href_name(h)).unwrap_or_default();
        match format {
            Some(f) => ext == f.to_ascii_lowercase(),
            None => ["jpg", "png", "tif"].contains(&ext.as_str()),
        }
    });
    match chosen {
        Some(href) => {
            let ext = ext_of(href_name(href)).unwrap_or_else(|| "jpg".to_string());
            Ok(Download {
                url: href.to_string(),
                name: format!("{id}~{suffix}.{ext}"),
            })
        }
        None => Err(fail(
            "asset-format-unavailable",
            format!("NASA has no {} rendition of `{id}` at {res}", format.unwrap_or("supported")),
            &format!(
                "offered: {}",
                if sized.is_empty() {
                    "none at this size".to_string()
                } else {
                    sized
                        .iter()
                        .map(|h| href_name(h).to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ),
        )),
    }
}

// ---------------------------------------------------------------- search

fn parse_opt_u64(argv: &[String], flag: &str) -> Result<Option<u64>, Value> {
    match get(argv, flag) {
        Some(s) => s
            .parse::<u64>()
            .map(Some)
            .map_err(|_| usage(&format!("{flag} takes a whole number, got `{s}`"))),
        None => Ok(None),
    }
}

fn policy(provider: &str) -> Value {
    match provider {
        "polyhaven" => json!({
            "accept": ["CC0-1.0"],
            "refuse": ["anything else"],
            "why": "Poly Haven publishes its library under CC0; no attribution is owed",
        }),
        "sketchfab" => json!({
            "accept": ["CC0-1.0 (cc0)", "CC-BY-4.0 (by)"],
            "refuse": ["by-sa", "by-nc*", "by-nd*", "standard", "editorial", "any model tagged NoAI", "not downloadable"],
            "why": "a film trims and re-times what it uses, which ND forbids; a published film is commercial use, which NC forbids",
            "auth": "search is anonymous; pulling a model needs a token",
        }),
        _ => json!({
            "accept": ["public-domain"],
            "refuse": ["items without a nasa_id"],
            "why": "NASA images are public domain; its logos, insignia and emblems are not",
        }),
    }
}

fn provider_note(provider: &str) -> &'static str {
    match provider {
        "polyhaven" => "a texture pull takes colour, normal, roughness, height, metal and ao maps where there are any",
        "sketchfab" => "search needs no token; a pull does, and the token is sent as a header only",
        _ => "NASA logos, insignia and emblems are not covered by the public-domain licence",
    }
}

/// `kin assets search`.
pub(crate) fn cmd_search(argv: &[String]) -> R {
    let provider = get(argv, "--provider").unwrap_or("");
    let kind = get(argv, "--kind").unwrap_or("");
    let query = get(argv, "--query").unwrap_or("").trim().to_string();
    if query.is_empty() {
        return Err(usage(SEARCH_USAGE));
    }
    let supplies: &[&str] = match provider {
        "polyhaven" => &["hdri", "texture", "model"],
        "sketchfab" => &["model"],
        "nasa" => &["image"],
        other => return Err(unknown_provider(other)),
    };
    let Some(want) = supplies.iter().find(|k| **k == kind).copied() else {
        return Err(fail(
            "asset-kind-unsupported",
            format!("{provider} does not supply `{kind}`"),
            &format!("{provider} supplies: {}", supplies.join(", ")),
        ));
    };
    let limit = match get(argv, "--limit") {
        Some(s) => s
            .parse::<usize>()
            .map_err(|_| usage(&format!("--limit takes a whole number, got `{s}`")))?,
        None => 12,
    }
    .clamp(1, 50);
    let min_tris = parse_opt_u64(argv, "--min-tris")?;
    let max_tris = parse_opt_u64(argv, "--max-tris")?;

    let (url, found): (String, Vec<Found>) = match provider {
        "polyhaven" => {
            let url = polyhaven_list_url(want).unwrap_or_default();
            let body = fetch_json(argv, &url, &[])?;
            let found = polyhaven_candidates(&body, want, &query, limit);
            (url, found)
        }
        "sketchfab" => {
            let mut found: Vec<Found> = Vec::new();
            let mut urls: Vec<String> = Vec::new();
            for licence in ["by", "cc0"] {
                let url = sketchfab_search_url(&query, limit, licence);
                let body = fetch_json(argv, &url, &[])?;
                for f in sketchfab_candidates(&body, limit, min_tris, max_tris) {
                    if !found.iter().any(|g| g.id == f.id) {
                        found.push(f);
                    }
                }
                urls.push(url);
            }
            found.truncate(limit);
            (urls.join(" + "), found)
        }
        _ => {
            let url = nasa_search_url(&query, limit);
            let body = fetch_json(argv, &url, &[])?;
            (url, nasa_candidates(&body, limit))
        }
    };
    let accepted = found.iter().filter(|f| f.accepted()).count();
    Ok(json!({
        "ok": true,
        "provider": provider,
        "kind": want,
        "query": query,
        "url": url,
        "candidates": found.len(),
        "accepted": accepted,
        "refused": found.len() - accepted,
        "results": found.iter().map(Found::to_json).collect::<Vec<_>>(),
        "licences": policy(provider),
        "note": provider_note(provider),
        "next": "kin assets pull <provider>:<id> --project <dir> --res 2k",
        "not_measured": PROVIDER_NOT_MEASURED,
    }))
}

// ---------------------------------------------------------------- pull

/// `kin assets pull <provider>:<id>`.
pub(crate) fn cmd_pull(argv: &[String], pos: &[String]) -> R {
    let spec = pos.get(2).map(String::as_str).unwrap_or("");
    let provider = spec.split_once(':').map(|(p, _)| p).unwrap_or("");
    // Only Sketchfab needs a token, so only Sketchfab reads one.
    let secret = if provider == "sketchfab" {
        sketchfab_token()
    } else {
        None
    };
    let out = pull(argv, spec, secret.as_deref());
    redact_result(out, secret.as_deref())
}

fn pull(argv: &[String], spec: &str, secret: Option<&str>) -> R {
    let Some((provider, id)) = spec.split_once(':') else {
        return Err(usage(PULL_USAGE));
    };
    if !safe_id(id) {
        return Err(fail(
            "asset-bad-id",
            format!("`{id}` is not an id this build will use as a path"),
            "ids are letters, digits, `-`, `_` and `.`; copy the id from kin assets search",
        ));
    }
    let Some(project) = get(argv, "--project") else {
        return Err(usage(PULL_USAGE));
    };
    let res = get(argv, "--res").unwrap_or("2k");
    if !RESOLUTIONS.contains(&res) {
        return Err(usage(&format!("--res takes 1k, 2k, 4k or 8k, got `{res}`")));
    }
    let format = get(argv, "--format");
    let pulled = match provider {
        "polyhaven" => pull_polyhaven(argv, project, id, res, format)?,
        "sketchfab" => pull_sketchfab(argv, project, id, format, secret)?,
        "nasa" => pull_nasa(argv, project, id, res, format)?,
        other => return Err(unknown_provider(other)),
    };
    finish(project, pulled)
}

fn pull_polyhaven(
    argv: &[String],
    project: &str,
    id: &str,
    res: &str,
    format: Option<&str>,
) -> Result<Pulled, Value> {
    let info = fetch_json(argv, &format!("https://api.polyhaven.com/info/{id}"), &[])?;
    let files = fetch_json(argv, &format!("https://api.polyhaven.com/files/{id}"), &[])?;
    let kind: &'static str = if files.get("hdri").is_some() {
        "hdri"
    } else if files.get("gltf").is_some() && info.get("type").and_then(Value::as_i64) != Some(1) {
        // Materials come as gltf samples too since 2026; type 1 says it is a material.
        "model"
    } else if files.get("Diffuse").is_some() {
        "texture"
    } else {
        return Err(fail(
            "asset-not-found",
            format!("Poly Haven has no downloadable files for `{id}`"),
            "check the id with kin assets search --provider polyhaven",
        ));
    };
    let default_format = match kind {
        "hdri" => "hdr",
        "texture" => "jpg",
        _ => "gltf",
    };
    let fmt = format.unwrap_or(default_format);
    if !polyhaven_formats(kind).contains(&fmt) {
        return Err(fail(
            "asset-format-unsupported",
            format!("Poly Haven {kind} comes as {}, not {fmt}", polyhaven_formats(kind).join(" or ")),
            "pass --format with one of those",
        ));
    }
    let picks = polyhaven_pick(&files, id, kind, res, fmt)?;
    let author = info
        .get("authors")
        .and_then(Value::as_object)
        .map(|a| a.keys().cloned().collect::<Vec<_>>().join(", "))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Poly Haven".to_string());
    let dir = asset_dir(project, "polyhaven", id);
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let mut files_out = Vec::new();
    for d in &picks {
        let target = dir.join(&d.name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;
        }
        fetch_to(argv, &d.url, &[], &target)?;
        files_out.push(target);
    }
    let maps = if kind == "texture" {
        polyhaven_other_maps(&files, res)
    } else {
        Vec::new()
    };
    Ok(Pulled {
        provider: "polyhaven",
        id: id.to_string(),
        kind,
        spdx: "CC0-1.0".to_string(),
        author,
        source_url: format!("https://polyhaven.com/a/{id}"),
        main: files_out[0].clone(),
        files: files_out,
        extra: json!({
            "resolution": res,
            "format": fmt,
            "maps_not_downloaded": maps,
        }),
    })
}

fn pull_sketchfab(
    argv: &[String],
    project: &str,
    uid: &str,
    format: Option<&str>,
    secret: Option<&str>,
) -> Result<Pulled, Value> {
    let fmt = format.unwrap_or("glb");
    if fmt != "glb" && fmt != "gltf" {
        return Err(fail(
            "asset-format-unsupported",
            format!("Sketchfab models come as glb or gltf, not {fmt}"),
            "pass --format glb or --format gltf",
        ));
    }
    let item = fetch_json(argv, &format!("https://api.sketchfab.com/v3/models/{uid}"), &[])?;
    let found = sketchfab_found(&item).ok_or_else(|| {
        fail(
            "asset-not-found",
            format!("Sketchfab returned no model `{uid}`"),
            "check the uid with kin assets search --provider sketchfab",
        )
    })?;
    sketchfab_gate(&found)?;
    let token = secret.ok_or_else(|| {
        fail(
            "sketchfab-no-token",
            SKETCHFAB_TOKEN_MISSING.to_string(),
            "kin assets doctor reports whether a token is found, as true or false",
        )
    })?;
    let auth = format!("Token {token}");
    let headers = [("Authorization", auth.as_str())];
    let download = fetch_json(
        argv,
        &format!("https://api.sketchfab.com/v3/models/{uid}/download"),
        &headers,
    )?;
    let (url, is_zip) = sketchfab_pick(&download, fmt)?;
    let dir = asset_dir(project, "sketchfab", uid);
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let mut files_out = Vec::new();
    let main = if is_zip {
        let zip = dir.join(format!("{uid}.zip"));
        fetch_to(argv, &url, &[], &zip)?;
        extract_zip(&zip, &dir)?;
        let gltf = find_gltf(&dir).ok_or_else(|| {
            fail(
                "sketchfab-no-gltf",
                "the archive holds no .gltf file".to_string(),
                "pull the glb instead, or unpack the archive by hand",
            )
        })?;
        files_out.push(zip);
        gltf
    } else {
        let glb = dir.join(format!("{uid}.glb"));
        fetch_to(argv, &url, &[], &glb)?;
        glb
    };
    files_out.push(main.clone());
    Ok(Pulled {
        provider: "sketchfab",
        id: uid.to_string(),
        kind: "model",
        spdx: found.spdx.clone(),
        author: found.author.clone(),
        source_url: found.source_url.clone(),
        main,
        files: files_out,
        extra: json!({
            "format": if is_zip { "gltf (zip, unpacked)" } else { "glb" },
            "tris": found.tris,
        }),
    })
}

fn pull_nasa(
    argv: &[String],
    project: &str,
    id: &str,
    res: &str,
    format: Option<&str>,
) -> Result<Pulled, Value> {
    let search = fetch_json(
        argv,
        &format!("https://images-api.nasa.gov/search?nasa_id={}&media_type=image", pct(id)),
        &[],
    )?;
    let found = search
        .get("collection")
        .and_then(|c| c.get("items"))
        .and_then(Value::as_array)
        .and_then(|items| items.iter().find_map(|it| nasa_found(it).filter(|f| f.id == id)))
        .ok_or_else(|| {
            fail(
                "asset-not-found",
                format!("NASA search returned no item `{id}`"),
                "check the nasa_id with kin assets search --provider nasa",
            )
        })?;
    let asset = fetch_json(argv, &format!("https://images-api.nasa.gov/asset/{}", pct(id)), &[])?;
    let pick = nasa_pick(&asset, id, res, format)?;
    let dir = asset_dir(project, "nasa", id);
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let target = dir.join(&pick.name);
    fetch_to(argv, &pick.url, &[], &target)?;
    Ok(Pulled {
        provider: "nasa",
        id: id.to_string(),
        kind: "image",
        spdx: "public-domain".to_string(),
        author: found.author.clone(),
        source_url: found.source_url.clone(),
        main: target.clone(),
        files: vec![target],
        extra: json!({
            "resolution": res,
            "note": "NASA logos, insignia and emblems are not covered by the public-domain licence",
        }),
    })
}

fn record_json(p: &Pulled, pulled_at: &str) -> Value {
    json!({
        "provider": p.provider,
        "id": p.id,
        "kind": p.kind,
        "spdx": p.spdx,
        "author": p.author,
        "source_url": p.source_url,
        "file": p.main.display().to_string(),
        "files": p.files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>(),
        "pulled_at": pulled_at,
        "extra": p.extra,
    })
}

/// Record the pulled file as a project asset through `kin asset add`, and write `source.json`.
fn finish(project: &str, p: Pulled) -> R {
    let dir = asset_dir(project, p.provider, &p.id);
    fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
    let record_path = dir.join("source.json");
    let record = record_json(&p, &today());
    fs::write(
        &record_path,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&record).unwrap_or_default()
        ),
    )
    .map_err(|e| io_err(&record_path, &e))?;

    let asset_id = format!("{}-{}", p.provider, p.id);
    let main = p.main.display().to_string();
    let add: Vec<String> = vec![
        "asset".into(),
        "add".into(),
        main.clone(),
        "--spdx".into(),
        p.spdx.clone(),
        "--source-url".into(),
        p.source_url.clone(),
        "--author".into(),
        p.author.clone(),
        "--id".into(),
        asset_id.clone(),
        "--kind".into(),
        p.kind.into(),
        "--project".into(),
        project.into(),
    ];
    let asset = cmd_asset(&add)?;
    let attribution = p.spdx != "CC0-1.0" && p.spdx != "public-domain";
    Ok(json!({
        "ok": true,
        "provider": p.provider,
        "id": p.id,
        "asset_id": asset_id,
        "kind": p.kind,
        "file": main,
        "files": p.files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>(),
        "record": record_path.display().to_string(),
        "licence": {
            "spdx": p.spdx,
            "author": p.author,
            "source_url": p.source_url,
            "attribution_required": attribution,
        },
        "asset": asset,
        "extra": p.extra,
        "offline": "a render reads the pulled file and its record; nothing here touches the network again",
        "not_measured": PROVIDER_NOT_MEASURED,
    }))
}

// ---------------------------------------------------------------- doctor

/// `kin assets doctor`. A token is reported as present or absent, never as a value.
pub(crate) fn cmd_doctor(_argv: &[String]) -> R {
    let present = sketchfab_token().is_some();
    Ok(json!({
        "ok": true,
        "providers": [
            {"name": "polyhaven", "kinds": ["hdri", "texture", "model"], "key": "none", "licence": "CC0-1.0"},
            {"name": "sketchfab", "kinds": ["model"], "key": "token for pulls only", "licence": ["CC0-1.0", "CC-BY-4.0"], "refuses": "NC, ND, SA, standard, editorial, NoAI"},
            {"name": "nasa", "kinds": ["image"], "key": "none", "licence": "public-domain", "not_covered": "logos, insignia, emblems"},
        ],
        "sketchfab_token": {
            "present": present,
            "read_from": ["SKETCHFAB_TOKEN", "~/.kinema/sketchfab-token.txt"],
        },
        "next": "kin assets search --provider polyhaven --kind hdri --query \"night city\"",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLY_LISTING: &str = include_str!("../tests/fixtures/providers/polyhaven_hdris.json");
    const POLY_FILES: &str = include_str!("../tests/fixtures/providers/polyhaven_files.json");
    const SKETCHFAB_SEARCH: &str =
        include_str!("../tests/fixtures/providers/sketchfab_search.json");
    const NASA_SEARCH: &str = include_str!("../tests/fixtures/providers/nasa_search.json");
    const NASA_ASSET: &str = include_str!("../tests/fixtures/providers/nasa_asset.json");

    fn fixture(text: &str) -> Value {
        serde_json::from_str(text).expect("fixture parses")
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kinema-providers-{}-{}",
            std::process::id(),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    #[test]
    fn polyhaven_search_ranks_by_matched_words_and_keeps_cc0() {
        let found = polyhaven_candidates(&fixture(POLY_LISTING), "hdri", "night city", 10);
        assert_eq!(found[0].id, "rainy_night_city", "two matched words rank first");
        assert_eq!(found.len(), 2, "an item with no matching word is left out");
        assert!(found.iter().all(|f| f.accepted() && f.spdx == "CC0-1.0"));
        assert_eq!(found[0].source_url, "https://polyhaven.com/a/rainy_night_city");
        assert_eq!(found[0].author, "Fixture Author");
    }

    #[test]
    fn polyhaven_pick_takes_the_hdri_and_the_model_with_its_includes() {
        let files = fixture(POLY_FILES);
        let hdr = polyhaven_pick(&files, "sky", "hdri", "2k", "hdr").expect("hdr at 2k");
        assert_eq!(hdr.len(), 1);
        assert_eq!(hdr[0].name, "sky.hdr");
        let exr = polyhaven_pick(&files, "sky", "hdri", "2k", "exr").expect("exr at 2k");
        assert_eq!(exr[0].url, "https://dl.example.test/sky_2k.exr");

        let model = polyhaven_pick(&files, "chair", "model", "1k", "gltf").expect("gltf at 1k");
        assert_eq!(model[0].name, "chair.gltf");
        let names: Vec<&str> = model.iter().map(|d| d.name.as_str()).collect();
        assert!(names.contains(&"chair_1k.bin"));
        assert!(names.contains(&"textures/chair_diff_1k.jpg"));

        let err = polyhaven_pick(&files, "chair", "model", "8k", "gltf").unwrap_err();
        assert_eq!(err["error"]["code"], "asset-format-unavailable");
    }

    #[test]
    fn polyhaven_texture_pulls_every_map() {
        let files = fixture(POLY_FILES);
        let picks = polyhaven_pick(&files, "wood", "texture", "2k", "jpg").expect("diffuse");
        let names: Vec<&str> = picks.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["wood_diffuse.jpg", "wood_normal.jpg"]);
        assert!(polyhaven_other_maps(&files, "2k").is_empty());
    }

    #[test]
    fn sketchfab_licence_accepts_only_cc0_and_by() {
        // Search results carry labels, not slugs (measured 2026-11-25).
        let label = |l: &str| sketchfab_licence(Some(&json!({ "uid": "x", "label": l })));
        assert_eq!(label("CC Attribution").unwrap(), "CC-BY-4.0");
        assert_eq!(label("CC0 Public Domain").unwrap(), "CC0-1.0");
        for refused in [
            "CC Attribution-NonCommercial-ShareAlike",
            "CC Attribution-NonCommercial",
            "CC Attribution-NoDerivs",
            "CC Attribution-ShareAlike",
            "Standard",
            "Editorial",
            "Free Standard",
        ] {
            assert!(label(refused).is_err(), "{refused} must be refused");
        }
        let ok = |slug: &str| sketchfab_licence(Some(&json!({ "slug": slug })));
        assert_eq!(ok("cc0").unwrap(), "CC0-1.0");
        assert_eq!(ok("by").unwrap(), "CC-BY-4.0");
        for refused in ["by-sa", "by-nc", "by-nd", "by-nc-sa", "st", "ed"] {
            assert!(ok(refused).is_err(), "{refused} must be refused");
        }
        assert!(sketchfab_licence(None).is_err(), "no licence is refused");
    }

    #[test]
    fn sketchfab_noai_tags_are_recognised_in_any_case() {
        for tag in ["NoAI", "noai", "no-ai", "No AI", "not for AI"] {
            let item = json!({ "tags": [{ "name": tag, "slug": tag }] });
            assert!(sketchfab_noai(&item), "`{tag}` must count as NoAI");
        }
        assert!(!sketchfab_noai(&json!({ "tags": [{ "name": "scifi", "slug": "scifi" }] })));
    }

    #[test]
    fn sketchfab_search_refuses_bad_licences_and_noai_items() {
        let found = sketchfab_candidates(&fixture(SKETCHFAB_SEARCH), 20, None, None);
        assert_eq!(found.len(), 7);
        let accepted: Vec<&str> = found
            .iter()
            .filter(|f| f.accepted())
            .map(|f| f.id.as_str())
            .collect();
        assert_eq!(accepted, vec!["aaaa1111", "bbbb2222"]);
        let code = |uid: &str| {
            found
                .iter()
                .find(|f| f.id == uid)
                .and_then(|f| f.refused.as_ref())
                .map(|r| r.0)
        };
        assert_eq!(code("cccc3333"), Some("sketchfab-licence-refused"));
        assert_eq!(code("dddd4444"), Some("sketchfab-licence-refused"));
        assert_eq!(code("eeee5555"), Some("sketchfab-noai-refused"));
        assert_eq!(code("gggg7777"), Some("sketchfab-noai-refused"));
        assert_eq!(code("ffff6666"), Some("sketchfab-licence-refused"));
        assert_eq!(found[0].spdx, "CC-BY-4.0");
        assert_eq!(found[0].author, "Fixture Maker");
        assert_eq!(found[0].source_url, "https://sketchfab.com/3d-models/fixture-ship-a-aaaa1111");
    }

    #[test]
    fn sketchfab_pull_gate_refuses_before_any_download() {
        let found = sketchfab_candidates(&fixture(SKETCHFAB_SEARCH), 20, None, None);
        let by_nc = found.iter().find(|f| f.id == "cccc3333").unwrap();
        let err = sketchfab_gate(by_nc).unwrap_err();
        assert_eq!(err["error"]["code"], "sketchfab-licence-refused");
        let noai = found.iter().find(|f| f.id == "eeee5555").unwrap();
        assert_eq!(sketchfab_gate(noai).unwrap_err()["error"]["code"], "sketchfab-noai-refused");
        let ok = found.iter().find(|f| f.id == "aaaa1111").unwrap();
        assert!(sketchfab_gate(ok).is_ok());
    }

    #[test]
    fn sketchfab_tri_filters_apply_to_face_count() {
        let body = fixture(SKETCHFAB_SEARCH);
        let all = sketchfab_candidates(&body, 20, None, None).len();
        let capped = sketchfab_candidates(&body, 20, None, Some(5000));
        assert!(capped.len() < all);
        assert!(capped.iter().all(|f| f.tris.is_none_or(|t| t <= 5000)));
    }

    #[test]
    fn sketchfab_pick_prefers_glb_and_falls_back_to_the_gltf_zip() {
        let both = json!({"glb": {"url": "https://dl.example.test/m.glb"}, "gltf": {"url": "https://dl.example.test/m.zip"}});
        assert_eq!(sketchfab_pick(&both, "glb").unwrap(), ("https://dl.example.test/m.glb".to_string(), false));
        assert_eq!(sketchfab_pick(&both, "gltf").unwrap(), ("https://dl.example.test/m.zip".to_string(), true));
        let zip_only = json!({"gltf": {"url": "https://dl.example.test/m.zip"}});
        assert!(sketchfab_pick(&zip_only, "glb").unwrap().1);
        assert_eq!(sketchfab_pick(&json!({}), "glb").unwrap_err()["error"]["code"], "sketchfab-no-download");
    }

    #[test]
    fn sketchfab_token_comes_from_env_then_file_and_is_trimmed() {
        let home = scratch("token-home");
        assert_eq!(sketchfab_token_from(None, Some(&home)), None, "no env, no file");
        assert_eq!(sketchfab_token_from(Some("   "), None), None, "blank env is not a token");
        assert_eq!(
            sketchfab_token_from(Some("  FAKE_TOKEN_123 \n"), Some(&home)).as_deref(),
            Some("FAKE_TOKEN_123")
        );
        fs::create_dir_all(home.join(".kinema")).unwrap();
        fs::write(home.join(".kinema").join("sketchfab-token.txt"), "FAKE_TOKEN_123\n").unwrap();
        assert_eq!(sketchfab_token_from(None, Some(&home)).as_deref(), Some("FAKE_TOKEN_123"));
    }

    #[test]
    fn missing_token_error_names_the_env_and_the_file_and_nothing_else() {
        assert_eq!(
            SKETCHFAB_TOKEN_MISSING,
            "no Sketchfab token found (set SKETCHFAB_TOKEN or create ~/.kinema/sketchfab-token.txt)"
        );
        let home = scratch("missing-home");
        assert!(sketchfab_token_from(None, Some(&home)).is_none());
    }

    #[test]
    fn token_never_appears_in_a_result() {
        let secret = "FAKE_TOKEN_123";
        // The download plan is the only place the token goes, as a header. The record a pull
        // writes and the search output are built from fixture data and never see it.
        let found = sketchfab_candidates(&fixture(SKETCHFAB_SEARCH), 20, None, None);
        let search = json!({"results": found.iter().map(Found::to_json).collect::<Vec<_>>()});
        assert!(!search.to_string().contains(secret));
        let pulled = Pulled {
            provider: "sketchfab",
            id: "aaaa1111".into(),
            kind: "model",
            spdx: "CC-BY-4.0".into(),
            author: "Fixture Maker".into(),
            source_url: "https://sketchfab.com/3d-models/fixture-ship-a-aaaa1111".into(),
            main: PathBuf::from("assets/sketchfab/aaaa1111/aaaa1111.glb"),
            files: vec![PathBuf::from("assets/sketchfab/aaaa1111/aaaa1111.glb")],
            extra: json!({"format": "glb"}),
        };
        assert!(!record_json(&pulled, "2026-11-24").to_string().contains(secret));
        // A value that did carry the secret is scrubbed on the way out.
        let leaked = json!({"error": {"message": format!("header was {secret}")}});
        assert!(!redact(leaked, Some(secret)).to_string().contains(secret));
    }

    #[test]
    fn nasa_search_is_public_domain_with_the_photographer_or_nasa_as_author() {
        let found = nasa_candidates(&fixture(NASA_SEARCH), 10);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|f| f.spdx == "public-domain" && f.accepted()));
        assert_eq!(found[0].author, "Fixture Photographer");
        assert_eq!(found[1].author, "NASA", "no photographer or centre falls back to NASA");
        assert_eq!(found[0].source_url, "https://images.nasa.gov/details/PIA00001");
    }

    #[test]
    fn nasa_pick_takes_the_sized_rendition_for_the_resolution() {
        let asset = fixture(NASA_ASSET);
        let two_k = nasa_pick(&asset, "PIA00001", "2k", Some("jpg")).expect("2k jpg");
        assert_eq!(two_k.url, "https://images-assets.nasa.gov/image/PIA00001/PIA00001~large.jpg");
        assert_eq!(two_k.name, "PIA00001~large.jpg");
        let eight_k = nasa_pick(&asset, "PIA00001", "8k", None).expect("8k original");
        assert!(eight_k.name.ends_with("~orig.tif"));
        assert!(nasa_pick(&asset, "PIA00001", "1k", Some("png")).is_err());
    }

    #[test]
    fn ids_and_relative_paths_are_kept_to_safe_forms() {
        assert!(safe_id("PIA00001"));
        assert!(safe_id("5fad2351e34f4c069a2eec45cce0824c"));
        assert!(safe_id("GSFC_20171208_Archive_e000123"));
        assert!(!safe_id("../etc"));
        assert!(!safe_id(".hidden"));
        assert!(!safe_id("a/b"));
        assert!(!safe_id(""));
        assert!(safe_rel("textures/a.jpg"));
        assert!(!safe_rel("../a.jpg"));
        assert!(!safe_rel("/abs.jpg"));
        assert!(!safe_rel("C:x.jpg"));
    }

    #[test]
    fn search_refuses_a_kind_the_provider_does_not_supply_and_a_missing_query() {
        let argv = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        let err = cmd_search(&argv(&["search", "--provider", "sketchfab", "--kind", "hdri", "--query", "x"])).unwrap_err();
        assert_eq!(err["error"]["code"], "asset-kind-unsupported");
        let err = cmd_search(&argv(&["search", "--provider", "nasa", "--kind", "image"])).unwrap_err();
        assert_eq!(err["error"]["code"], "usage");
        let err = cmd_search(&argv(&["search", "--provider", "flickr", "--kind", "image", "--query", "x"])).unwrap_err();
        assert_eq!(err["error"]["code"], "asset-unknown-provider");
    }

    #[test]
    fn urls_escape_the_query() {
        assert_eq!(pct("sci-fi spaceship"), "sci-fi%20spaceship");
        assert!(sketchfab_search_url("a&b", 99, "by").contains("q=a%26b"));
        assert!(sketchfab_search_url("a", 99, "by").ends_with("&license=by&count=24"));
    }
}
