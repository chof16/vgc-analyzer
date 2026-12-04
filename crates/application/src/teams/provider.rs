use url::Url;

use vgc_core::{AppError, ErrorCode, MAX_TEAM_BYTES, TeamSource, error};

pub(super) struct Location {
    pub url: Url,
    pub host: &'static str,
    pub source: TeamSource,
}

pub(super) struct Acquired {
    pub text: String,
    pub title: Option<String>,
    pub original: Option<String>,
    pub format: Option<String>,
    pub note: Option<&'static str>,
}

pub(super) fn location(input: &str) -> Result<Location, AppError> {
    let invalid = || error(ErrorCode::InvalidInput);
    if input.len() > 2048
        || input.contains(['%', '\\'])
        || input.contains("/../")
        || input.contains("/./")
    {
        return Err(invalid());
    }
    let url = Url::parse(input).map_err(|_| invalid())?;
    let authority = input
        .strip_prefix("https://")
        .and_then(|s| s.split('/').next())
        .ok_or_else(invalid)?;
    if url.scheme() != "https"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || authority != url.host_str().unwrap_or("")
    {
        return Err(invalid());
    }
    let host = url.host_str().ok_or_else(invalid)?;
    let path = url.path();
    match host {
        "pokepast.es" => {
            let id = path
                .strip_prefix('/')
                .and_then(|s| {
                    s.strip_suffix("/raw")
                        .or_else(|| s.strip_suffix('/'))
                        .or(Some(s))
                })
                .ok_or_else(invalid)?;
            if id.len() != 16
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(invalid());
            }
            Ok(Location {
                url: Url::parse(&format!("https://pokepast.es/{id}/raw")).map_err(|_| invalid())?,
                host: "pokepast.es",
                source: TeamSource::Pokepaste,
            })
        }
        "www.vrpastes.com" | "vrpastes.com" => {
            let id = path
                .strip_prefix('/')
                .unwrap_or("")
                .strip_suffix('/')
                .unwrap_or(path.trim_start_matches('/'));
            if id.len() != 8 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(invalid());
            }
            Ok(Location {
                url: Url::parse(&format!(
                    "https://vrpaste-backend.vercel.app/api/paste/{id}?lang=english"
                ))
                .map_err(|_| invalid())?,
                host: "vrpaste-backend.vercel.app",
                source: TeamSource::VrPastes,
            })
        }
        "psim.us" | "play.pokemonshowdown.com" | "teams.pokemonshowdown.com" => {
            let prefix = if host == "teams.pokemonshowdown.com" {
                "/view/"
            } else {
                "/t/"
            };
            let locator = path.strip_prefix(prefix).ok_or_else(invalid)?;
            let (id, secret) = locator
                .split_once('-')
                .map(|(id, secret)| (id, Some(secret)))
                .unwrap_or((locator, None));
            if id.is_empty()
                || id.len() > 20
                || !id.bytes().all(|b| b.is_ascii_digit())
                || secret.is_some_and(|s| {
                    !(12..=64).contains(&s.len())
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                })
            {
                return Err(invalid());
            }
            let mut endpoint = Url::parse("https://teams.pokemonshowdown.com/api/getteam")
                .map_err(|_| invalid())?;
            {
                let mut query = endpoint.query_pairs_mut();
                query.append_pair("teamid", id).append_pair("full", "1");
                if let Some(secret) = secret {
                    query.append_pair("password", secret);
                }
            }
            Ok(Location {
                url: endpoint,
                host: "teams.pokemonshowdown.com",
                source: TeamSource::ShowdownTeam,
            })
        }
        _ => Err(invalid()),
    }
}

pub(super) fn decode(location: &Location, bytes: &[u8]) -> Result<Acquired, AppError> {
    if bytes.len() > MAX_TEAM_BYTES {
        return Err(error(ErrorCode::LimitExceeded));
    }
    if location.source == TeamSource::Pokepaste {
        return Ok(Acquired {
            text: vgc_pokemon_data::preflight(bytes)?.into(),
            title: None,
            original: None,
            format: None,
            note: None,
        });
    }
    let bytes = if location.source == TeamSource::ShowdownTeam {
        bytes.strip_prefix(b"]").unwrap_or(bytes)
    } else {
        bytes
    };
    vgc_replay_parser::preflight(bytes, true)?;
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| error(ErrorCode::InvalidInput))?;
    let object = value
        .as_object()
        .filter(|v| v.len() <= 32)
        .ok_or_else(|| error(ErrorCode::InvalidInput))?;
    for key in ["hasPassword", "is_encrypted", "is_public"] {
        if object.get(key).is_some_and(|v| !v.is_boolean()) {
            return Err(error(ErrorCode::InvalidInput));
        }
    }
    if object.contains_key("actionerror")
        || object.contains_key("error")
        || object.get("hasPassword").is_some_and(|v| v == true)
        || object.get("is_encrypted").is_some_and(|v| v == true)
    {
        return Err(error(ErrorCode::Inaccessible));
    }
    let format = match object.get("format") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) if s.is_empty() => None,
        Some(serde_json::Value::String(s)) if vgc_pokemon_data::label(s) => Some(s.clone()),
        _ => return Err(error(ErrorCode::InvalidInput)),
    };
    let title = object
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| vgc_pokemon_data::label(s))
        .map(String::from);
    match location.source {
        TeamSource::ShowdownTeam => {
            let packed = object
                .get("team")
                .and_then(|v| v.as_str())
                .ok_or_else(|| error(ErrorCode::Inaccessible))?;
            let text = vgc_pokemon_data::packed_to_text(packed)?;
            Ok(Acquired {
                text,
                title,
                original: Some(packed.into()),
                format,
                note: Some(
                    "Showdown's packed source omits default-valued fields. Empty fields remain unspecified; no default spread, level or ability is reconstructed.",
                ),
            })
        }
        TeamSource::VrPastes => {
            let text = vgc_pokemon_data::structured_to_text(
                object
                    .get("teams")
                    .ok_or_else(|| error(ErrorCode::InvalidInput))?,
            )?;
            Ok(Acquired {
                text,
                title,
                original: None,
                format,
                note: Some(
                    "VRPastes supplies normalized provider-reported fields. The original paste and its omission history are unavailable; upstream defaults cannot be distinguished from submitted values. Hidden or absent EVs/IVs stay unspecified.",
                ),
            })
        }
        _ => Err(error(ErrorCode::Unsupported)),
    }
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
