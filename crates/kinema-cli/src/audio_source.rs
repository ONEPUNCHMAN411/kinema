//! `kin assets audio search|pull|doctor`: recorded sound from a real library.
//!
//! The engine is rights-clean by construction, so for a long time `kin audio synth` was the only
//! voice a film had. Calibration round 1 rated 23 of its 26 clips "AI-made", and the cause was the
//! source rather than the parameters, so the app has to be able to use recordings. This module is
//! that path: a search over Openverse (CC0, CC BY and CC BY-SA only), a fetch that decodes to
//! 48 kHz, resamples with the engine's own sinc rather than a library's, and pins the bytes with a
//! record beside them.
//!
//! Nothing here runs during a render. A bake reads the pinned WAV and its record, so a film is
//! still deterministic and offline once its sounds are pulled; the network is fetch-time only.

use super::*;

/// Named by this path and absent: a licence cannot be cleared by a machine.
pub(crate) const AUDIO_NOT_MEASURED: [&str; 3] = [
    "whether the uploader actually owns what they uploaded",
    "whether a sound is recognisable as library stock",
    "measured loudness against a standard that needs dialogue (this build has no gated dialogue meter)",
];

/// `kin assets audio <verb>`.
pub(crate) fn cmd_audio(argv: &[String]) -> R {
    let pos = positionals(argv);
    match pos.get(2).map(String::as_str).unwrap_or("") {
        "search" => audio_search(argv, &pos),
        "pull" => audio_pull(argv, &pos),
        "doctor" => audio_doctor(argv),
        other => Err(usage(&format!(
            "`kin assets audio {other}` is not a verb\n\
             kin assets audio search \"<query>\" [--limit n] [--from-file <response.json>]\n\
             kin assets audio pull --search <response.json> (--index n | --key <source:id>) [--out <dir>] [--from-file <audio>] [--project <dir>]\n\
             kin assets audio doctor [--probe]"
        ))),
    }
}

fn media_err(e: kinema_media::MediaError) -> Value {
    json!({ "ok": false, "error": e.to_json() })
}

/// Fetch bytes with curl. The repo already shells out for bun and chrome; a request with a token
/// header is one line this way rather than a new dependency, and `KINEMA_CURL` names another binary.
fn http_get(url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>, Value> {
    let curl = std::env::var("KINEMA_CURL").unwrap_or_else(|_| "curl".to_string());
    let mut cmd = std::process::Command::new(&curl);
    cmd.args(["-sS", "-L", "--max-time", "60", "-A", "kinema audio import"]);
    for (name, value) in headers {
        cmd.args(["-H", &format!("{name}: {value}")]);
    }
    cmd.arg(url);
    let out = cmd.output().map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "audio-no-curl",
                "message": format!("cannot run `{curl}`: {e}"),
                "hint": "curl ships with Windows 10 and later; set KINEMA_CURL to its full path if it is not on PATH",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        })
    })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-fetch-failed",
                "message": format!(
                    "`{curl}` exited with {}: {}",
                    out.status.code().unwrap_or(-1),
                    stderr.trim()
                ),
                "hint": "a 429 means the anonymous limit is spent (20/min, 200/day); wait, or set FREESOUND_TOKEN",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
                "url": url,
            }
        }));
    }
    if out.stdout.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-fetch-empty",
                "message": format!("`{url}` returned no bytes"),
                "hint": "check that the url is the item's audio file and not its landing page",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        }));
    }
    Ok(out.stdout)
}

/// The keys this build knows how to use, by name only. A token is never printed.
fn key_state() -> Vec<Value> {
    kinema_audio::import::OPTIONAL_KEYS
        .iter()
        .map(|(name, note)| {
            json!({
                "name": name,
                "set": std::env::var(name).map(|v| !v.trim().is_empty()).unwrap_or(false),
                "raise": note,
            })
        })
        .collect()
}

fn quota(method: &str) -> Value {
    json!({
        "method": method,
        "anonymous_per_minute": kinema_audio::import::ANON_PER_MINUTE,
        "anonymous_per_day": kinema_audio::import::ANON_PER_DAY,
        "estimate": "about 20 cues with alternatives a day on the anonymous limit",
        "accounted": false,
        "note": "this build keeps no counter, so a remaining figure would be a guess and is not reported",
    })
}

fn licences() -> Value {
    json!({
        "accept": ["CC0-1.0", "CC-BY-4.0", "CC-BY-3.0"],
        "accept_with_warning": ["CC-BY-SA-4.0", "CC-BY-SA-3.0"],
        "refuse": ["CC-BY-ND-*", "CC-BY-NC-*", "anything unmapped"],
        "why": "a film trims, re-times and stretches a cue, which ND forbids; a published film is commercial use, which NC forbids",
    })
}

fn audio_search(argv: &[String], pos: &[String]) -> R {
    let Some(query) = pos.get(3) else {
        return Err(usage(
            "kin assets audio search \"<query>\" [--limit n] [--from-file <response.json>]",
        ));
    };
    let limit = get(argv, "--limit")
        .map(|s| {
            s.parse::<u32>()
                .map_err(|_| usage(&format!("--limit takes a whole number, got `{s}`")))
        })
        .transpose()?
        .unwrap_or(12);
    let url = kinema_audio::import::search_url(query, limit);
    let (body, method) = match get(argv, "--from-file") {
        Some(file) => {
            let path = PathBuf::from(file);
            (fs::read(&path).map_err(|e| io_err(&path, &e))?, "from-file")
        }
        None => {
            // Documented, and it raises the limit; neither is required.
            let token = std::env::var("FREESOUND_TOKEN")
                .ok()
                .filter(|t| !t.trim().is_empty());
            let mut headers: Vec<(&str, &str)> = Vec::new();
            if let Some(token) = token.as_deref() {
                headers.push(("X-Freesound-Token", token));
            }
            (http_get(&url, &headers)?, "openverse")
        }
    };
    let response: Value = serde_json::from_slice(&body).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "audio-bad-response",
                "message": format!("the search response is not JSON: {e}"),
                "hint": "Openverse answers `{\"result_count\":n,\"results\":[...]}`; --from-file must hold that, not audio",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        })
    })?;
    // A refused request is not an empty result.
    if let (None, Some(why)) = (response.get("results"), response.get("detail").and_then(Value::as_str)) {
        return Err(json!({"ok": false, "error": {"code": "audio-search-refused", "message": format!("the search service said no: {why}"), "hint": "wait as long as it says, use sounds already on disk (kin audio kit <folder>), or --from-file with an earlier answer", "fix_op": null, "doc": "docs/AUDIO-SOURCING.md"}}));
    }
    let found = kinema_audio::import::candidates(&response);
    let accepted = found.iter().filter(|c| c.usage.accepted()).count();
    Ok(json!({
        "ok": true,
        "query": query,
        "url": url,
        "method": method,
        "result_count": response.get("result_count").and_then(Value::as_u64),
        "candidates": found.len(),
        "accepted": accepted,
        "refused": found.len() - accepted,
        "results": found.iter().map(|c| c.to_json()).collect::<Vec<_>>(),
        "licences": licences(),
        "quota": quota(method),
        "keys": key_state(),
        "next": "kin assets audio pull --search <response.json> --index 1 --out assets/audio",
        "not_measured": AUDIO_NOT_MEASURED,
    }))
}

fn audio_pull(argv: &[String], _pos: &[String]) -> R {
    let Some(search) = get(argv, "--search") else {
        return Err(usage(
            "kin assets audio pull --search <response.json> (--index n | --key <source:id>) [--out <dir>] [--from-file <audio>] [--project <dir>]",
        ));
    };
    let search_path = PathBuf::from(search);
    let raw = fs::read(&search_path).map_err(|e| io_err(&search_path, &e))?;
    // Either an Openverse response or the JSON `kin assets audio search` printed.
    let parsed: Value = serde_json::from_slice(&raw).map_err(|e| {
        json!({
            "ok": false,
            "error": {
                "code": "audio-bad-response",
                "message": format!("{} is not JSON: {e}", search_path.display()),
                "hint": "point --search at what `kin assets audio search` wrote, or at a saved Openverse response",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        })
    })?;
    let response = match parsed.get("results") {
        Some(results) if parsed.get("results").map(|r| r.is_array()).unwrap_or(false) => {
            json!({ "results": results })
        }
        _ => parsed,
    };
    let found = kinema_audio::import::candidates(&response);
    if found.is_empty() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-no-candidates",
                "message": "the search response holds no audio items",
                "hint": "search again with a plainer query, or check that the response came from the audio endpoint",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        }));
    }
    let index = get(argv, "--index")
        .map(|s| {
            s.parse::<usize>()
                .map_err(|_| usage(&format!("--index takes a whole number, got `{s}`")))
        })
        .transpose()?;
    let key = get(argv, "--key");
    let chosen = match (key, index) {
        (Some(k), _) => found.iter().find(|c| c.key() == k),
        (None, Some(i)) if i >= 1 && i <= found.len() => Some(&found[i - 1]),
        (None, Some(i)) => {
            return Err(usage(&format!(
                "--index {i} is outside 1..={0}; the search found {0} items",
                found.len()
            )))
        }
        (None, None) if found.len() == 1 => Some(&found[0]),
        (None, None) => {
            return Err(usage(
                "name the item: --index n (1-based, in the order the search printed) or --key <source:id>",
            ))
        }
    };
    let Some(candidate) = chosen else {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-no-such-item",
                "message": format!("no result matches `{}`", key.unwrap_or("?")),
                "hint": "keys look like `freesound:12345` or `jamendo:678`; search again to see them",
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
            }
        }));
    };
    // The policy is enforced here, not left to the caller's judgement.
    if !candidate.usage.accepted() {
        return Err(json!({
            "ok": false,
            "error": {
                "code": "audio-licence-refused",
                "message": format!("`{}` is {} and this build will not pull it", candidate.title, candidate.spdx),
                "hint": candidate.refused_because.unwrap_or("the licence is not one this build maps"),
                "fix_op": null,
                "doc": "docs/AUDIO-SOURCING.md",
                "item": candidate.to_json(),
            }
        }));
    }

    // The bytes: a local file when given (offline tests, hand-collected samples), otherwise the url.
    let (bytes, extension) = match get(argv, "--from-file") {
        Some(file) => {
            let path = PathBuf::from(file);
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("wav")
                .to_ascii_lowercase();
            (fs::read(&path).map_err(|e| io_err(&path, &e))?, ext)
        }
        None => {
            let ext = kinema_audio::import::extension_of(&candidate.url).ok_or_else(|| {
                json!({
                    "ok": false,
                    "error": {
                        "code": "audio-unsupported-url",
                        "message": format!("`{}` does not end in a format this build decodes", candidate.url),
                        "hint": "supported: wav, mp3, ogg, flac, m4a/aac; a zip or a player page is not an audio file",
                        "fix_op": null,
                        "doc": "docs/AUDIO-SOURCING.md",
                    }
                })
            })?;
            (http_get(&candidate.url, &[])?, ext.to_string())
        }
    };

    let decoded =
        kinema_media::audio::decode_audio_bytes(&bytes, Some(&extension)).map_err(media_err)?;
    let rate = get(argv, "--rate")
        .map(|s| {
            s.parse::<u32>()
                .map_err(|_| usage(&format!("--rate takes a whole number, got `{s}`")))
        })
        .transpose()?
        .unwrap_or(48_000);
    let wav = kinema_audio::import::to_rate(&decoded, rate);
    let (wav_bytes, clipped) =
        kinema_audio::wavwrite::write_wav_counted(&wav, 24).map_err(audio_err)?;

    // A file id that is safe on every filesystem: the provider key with `:` replaced.
    let id = get(argv, "--id")
        .map(str::to_string)
        .unwrap_or_else(|| candidate.key().replace(':', "-"));
    let out_dir = PathBuf::from(get(argv, "--out").unwrap_or("assets/audio"));
    fs::create_dir_all(&out_dir).map_err(|e| io_err(&out_dir, &e))?;
    let wav_path = out_dir.join(format!("{id}.wav"));
    fs::write(&wav_path, &wav_bytes).map_err(|e| io_err(&wav_path, &e))?;
    let original_path = out_dir.join(format!("{id}.{extension}"));
    if get(argv, "--from-file")
        .map(|f| Path::new(f) != original_path.as_path())
        .unwrap_or(true)
    {
        fs::write(&original_path, &bytes).map_err(|e| io_err(&original_path, &e))?;
    }

    let digest = deps::hash_bytes(&wav_bytes);
    let mut record = kinema_audio::import::pin(candidate, &wav, &digest);
    record["original"] = json!(original_path.display().to_string());
    record["original_sha256"] = json!(deps::hash_bytes(&bytes));
    record["original_format"] = json!(extension);
    record["resampled_from_hz"] = json!(decoded.sample_rate);
    record["query"] = json!(get(argv, "--query").unwrap_or(""));
    record["pulled_at"] = json!(today());
    record["file"] = json!(wav_path.display().to_string());
    record["clipped_samples"] = json!(clipped);
    let record_path = out_dir.join(format!("{id}.json"));
    fs::write(
        &record_path,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&record).unwrap_or_default()
        ),
    )
    .map_err(|e| io_err(&record_path, &e))?;

    // Recording it as a project asset is the same path a 3D model takes: licence, digest, journal.
    let mut asset = Value::Null;
    if let Some(project) = get(argv, "--project") {
        let add = vec![
            "asset".to_string(),
            "add".to_string(),
            wav_path.display().to_string(),
            "--spdx".to_string(),
            candidate.spdx.clone(),
            "--source-url".to_string(),
            if candidate.landing_url.is_empty() {
                candidate.url.clone()
            } else {
                candidate.landing_url.clone()
            },
            "--author".to_string(),
            candidate.creator.clone(),
            "--id".to_string(),
            id.clone(),
            "--project".to_string(),
            project.to_string(),
        ];
        asset = cmd_asset(&add)?;
    }

    Ok(json!({
        "ok": true,
        "file": wav_path.display().to_string(),
        "record": record_path.display().to_string(),
        "original": original_path.display().to_string(),
        "digest": digest,
        "sample_rate": wav.sample_rate,
        "channels": wav.channels,
        "duration_s": (wav.duration() * 1000.0).round() / 1000.0,
        "licence": {
            "spdx": candidate.spdx,
            "usage": candidate.usage.name(),
            "share_alike": candidate.usage == kinema_audio::import::Use::AcceptShareAlike,
            "attribution": candidate.attribution,
            "licence_url": candidate.licence_url,
            "warning": if candidate.usage == kinema_audio::import::Use::AcceptShareAlike {
                "share-alike: a film that adapts this cue may have to carry the same licence; `kin credits` reports it"
            } else {
                "credit the author in the credits; nothing else is required"
            },
        },
        "asset": asset,
        "offline": "a bake reads the pinned WAV and this record; nothing here touches the network again",
        "not_measured": AUDIO_NOT_MEASURED,
    }))
}

fn audio_doctor(argv: &[String]) -> R {
    let keys = key_state();
    let any_key = keys.iter().any(|k| k["set"] == json!(true));
    // A probe is opt-in: doctor is useful offline and must not spend quota by surprise.
    let (reachable, probe_note) = if has(argv, "--probe") {
        let url = kinema_audio::import::search_url("test", 1);
        match http_get(&url, &[]) {
            Ok(body) => {
                let parsed: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let ok = parsed.get("results").is_some();
                (
                    json!(ok),
                    json!(if ok {
                        "the audio endpoint answered with results"
                    } else {
                        "the host answered, but not with a search response"
                    }),
                )
            }
            Err(e) => (json!(false), e["error"]["message"].clone()),
        }
    } else {
        (
            Value::Null,
            json!("not probed; pass --probe to spend one anonymous search"),
        )
    };
    Ok(json!({
        "ok": true,
        "can_fetch": true,
        "method": "curl subprocess; `KINEMA_CURL` overrides the binary",
        "keys": keys,
        "keys_optional": !any_key,
        "reachable": reachable,
        "probe": probe_note,
        "quota": quota(if any_key { "keyed" } else { "anonymous" }),
        "licences": licences(),
        "signup": {
            "freesound": "https://freesound.org/apiv2/apply: set FREESOUND_TOKEN to raise the search limit",
            "jamendo": "https://developer.jamendo.com: set JAMENDO_CLIENT_ID for music above the anonymous limit",
            "neither": "not needed; the anonymous path works at 20/min and 200/day",
        },
        "next": [
            "kin assets audio search \"metal impact\" --limit 10",
            "kin assets audio pull --search response.json --index 1 --out assets/audio --project .",
            "kin audio pick --role impact --candidates assets/audio",
        ],
        "not_measured": AUDIO_NOT_MEASURED,
    }))
}
