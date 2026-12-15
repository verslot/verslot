use std::time::{Duration, Instant};

use serde_json::Value;
use ureq::Agent;

use crate::download;
use crate::target::Version;

use super::{METADATA_LIMIT, parse_supported_version, read_metadata_response};

const CATALOG: &str = "https://registry.npmjs.org/pnpm";

pub(crate) fn catalog_versions() -> Result<Vec<Version>, String> {
    parse_catalog(&fetch_metadata(&download::download_agent(), CATALOG)?)
}

fn fetch_metadata(agent: &Agent, url: &str) -> Result<Value, String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let response = agent
        .get(url)
        .header("User-Agent", concat!("verslot/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.npm.install-v1+json")
        .header("Accept-Encoding", "gzip")
        .config()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .call()
        .map_err(|error| format!("fetch pnpm catalog: {error}"))?;
    if response.status().as_u16() != 200 {
        return Err(format!(
            "fetch pnpm catalog: expected HTTP 200, received {}",
            response.status()
        ));
    }
    read_metadata_response(response, METADATA_LIMIT, deadline)
}

fn parse_catalog(metadata: &Value) -> Result<Vec<Version>, String> {
    if metadata["name"].as_str() != Some("pnpm") {
        return Err("pnpm catalog has an unexpected package name".to_owned());
    }
    let releases = metadata["versions"]
        .as_object()
        .ok_or("pnpm catalog has no versions object")?;
    let mut versions = Vec::new();
    for (text, release) in releases {
        let Some(version) = parse_supported_version(text) else {
            continue;
        };
        if release["name"].as_str() == Some("pnpm") && release["version"].as_str() == Some(text) {
            versions.push(version);
        }
    }
    versions.sort_unstable_by_key(|version| (version.major, version.minor, version.patch));
    Ok(versions)
}

#[cfg(test)]
mod tests;
