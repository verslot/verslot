use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;
use ureq::Agent;

use crate::distribution::ArchiveFormat;
use crate::download::{self, ARCHIVE_LIMIT, GithubResource};
use crate::installation::{real_directory, regular_file};
use crate::target::{Target, Tool, Version};
use crate::terminal::progress::Progress;

const RELEASES: &str = "https://api.github.com/repos/pnpm/pnpm/releases";
const DOWNLOADS: &str = "https://github.com/pnpm/pnpm/releases/download";
const METADATA_LIMIT: u64 = 16 * 1024 * 1024;
const RECEIPT: &str = ".verslot-install";

pub(crate) mod catalog;

pub(crate) const MIN_VERSION: Version = Version {
    major: 10,
    minor: 12,
    patch: 1,
};

pub(crate) fn unsupported_version_message() -> String {
    format!("Verslot supports pnpm {MIN_VERSION} or later.")
}

#[derive(Debug)]
pub(crate) struct Distribution {
    filename: String,
    format: Option<ArchiveFormat>,
}

impl Distribution {
    pub(crate) fn current(version: Version) -> Result<Self, String> {
        let environment = if cfg!(target_env = "gnu") { "gnu" } else { "" };
        Self::for_platform(
            version,
            std::env::consts::OS,
            std::env::consts::ARCH,
            environment,
        )
    }

    fn for_platform(
        version: Version,
        os: &str,
        arch: &str,
        environment: &str,
    ) -> Result<Self, String> {
        if version < MIN_VERSION {
            return Err(unsupported_version_message());
        }
        let arch = match arch {
            "x86_64" => "x64",
            "aarch64" => "arm64",
            _ => return Err(format!("unsupported pnpm architecture: {arch}")),
        };
        let standalone = version.major == 10;
        let (os, extension) = match (os, environment, standalone) {
            ("windows", _, true) => ("win", ".exe"),
            ("windows", _, false) => ("win32", ".zip"),
            ("macos", _, true) => ("macos", ""),
            ("macos", _, false) => ("darwin", ".tar.gz"),
            ("linux", "gnu", true) => ("linux", ""),
            ("linux", "gnu", false) => ("linux", ".tar.gz"),
            _ => {
                return Err(format!(
                    "unsupported pnpm platform: os={os}, environment={environment}"
                ));
            }
        };
        Ok(Self {
            filename: format!("pnpm-{os}-{arch}{extension}"),
            format: match extension {
                ".zip" => Some(ArchiveFormat::Zip),
                ".tar.gz" => Some(ArchiveFormat::TarGz),
                _ => None,
            },
        })
    }
}

#[derive(Debug)]
struct Asset {
    url: String,
    digest: String,
    size: u64,
}

fn release_version(metadata: &Value) -> Result<Version, String> {
    if metadata["draft"].as_bool() != Some(false) || metadata["prerelease"].as_bool() != Some(false)
    {
        return Err("pnpm release is a draft, prerelease, or has invalid metadata".to_owned());
    }
    metadata["tag_name"]
        .as_str()
        .and_then(parse_release_tag)
        .ok_or_else(|| "invalid or unsupported pnpm release tag".to_owned())
}

fn parse_release_tag(tag: &str) -> Option<Version> {
    parse_supported_version(tag.strip_prefix('v')?)
}

fn parse_supported_version(version: &str) -> Option<Version> {
    let target = format!("pnpm@{version}").parse::<Target>().ok()?;
    (target.version >= MIN_VERSION).then_some(target.version)
}

fn select_asset(
    metadata: &Value,
    version: Version,
    distribution: &Distribution,
) -> Result<Asset, String> {
    if release_version(metadata)? != version {
        return Err("pnpm release version does not match the requested target".to_owned());
    }
    let assets = metadata["assets"]
        .as_array()
        .ok_or("pnpm release has no assets")?;
    let mut matching = assets
        .iter()
        .filter(|asset| asset["name"].as_str() == Some(&distribution.filename));
    let asset = matching.next().ok_or_else(|| {
        format!("pnpm@{version} has no official standalone artifact for this platform")
    })?;
    let url = format!("{DOWNLOADS}/v{version}/{}", distribution.filename);
    let size = asset["size"]
        .as_u64()
        .filter(|size| (1..=ARCHIVE_LIMIT).contains(size))
        .ok_or("invalid pnpm release asset size")?;
    if matching.next().is_some()
        || asset["state"].as_str() != Some("uploaded")
        || asset["browser_download_url"].as_str() != Some(&url)
    {
        return Err("invalid or duplicate official pnpm release asset".to_owned());
    }
    let digest = asset["digest"]
        .as_str()
        .and_then(|text| text.strip_prefix("sha256:"))
        .ok_or("pnpm release asset has no SHA-256 digest")?;
    validate_digest(digest).map_err(|error| error.to_string())?;
    Ok(Asset {
        url,
        digest: digest.to_owned(),
        size,
    })
}

fn fetch_json(
    agent: &Agent,
    url: &str,
    limit: u64,
    deadline: Instant,
) -> Result<Option<Value>, String> {
    let Some(response) =
        download::fetch_github_response(agent, url, GithubResource::Metadata, deadline)?
    else {
        return Ok(None);
    };
    read_metadata_response(response, limit, deadline).map(Some)
}

fn read_metadata_response(
    mut response: ureq::http::Response<ureq::Body>,
    limit: u64,
    deadline: Instant,
) -> Result<Value, String> {
    let encoding = response
        .headers()
        .get("content-encoding")
        .map(|value| value.to_str().map(str::to_owned))
        .transpose()
        .map_err(|_| "invalid pnpm metadata content encoding")?
        .unwrap_or_else(|| "identity".to_owned());
    let mut bytes = Vec::new();
    download::copy_bounded(
        &mut response.body_mut().as_reader(),
        &mut bytes,
        limit,
        deadline,
    )?;
    parse_metadata_body(&bytes, &encoding, limit, deadline)
}

fn parse_metadata_body(
    bytes: &[u8],
    encoding: &str,
    limit: u64,
    deadline: Instant,
) -> Result<Value, String> {
    let mut decoded = Vec::new();
    let bytes = match encoding {
        encoding if encoding.eq_ignore_ascii_case("identity") => bytes,
        encoding if encoding.eq_ignore_ascii_case("gzip") => {
            download::copy_bounded(
                &mut flate2::read::MultiGzDecoder::new(bytes),
                &mut decoded,
                limit,
                deadline,
            )?;
            &decoded
        }
        _ => return Err("unsupported pnpm metadata content encoding".to_owned()),
    };
    serde_json::from_slice(bytes).map_err(|error| format!("read pnpm metadata: {error}"))
}

pub(crate) fn latest_version() -> Result<Version, String> {
    let metadata = fetch_json(
        &download::download_agent(),
        &format!("{RELEASES}/latest"),
        METADATA_LIMIT,
        Instant::now() + Duration::from_secs(60),
    )?
    .ok_or("official pnpm latest release is unavailable")?;
    release_version(&metadata)
}

pub(crate) fn download_archive(
    version: Version,
    archive: &Path,
    progress: &mut Progress<'_>,
) -> Result<String, String> {
    let distribution = Distribution::current(version)?;
    let agent = download::download_agent();
    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    progress.stage("Preparing");
    let metadata = fetch_json(
        &agent,
        &format!("{RELEASES}/tags/v{version}"),
        METADATA_LIMIT,
        deadline,
    )?;
    let metadata = metadata.ok_or("official pnpm release is unavailable")?;
    let asset = select_asset(&metadata, version, &distribution)?;
    progress.stage("Downloading");
    let mut response =
        download::fetch_github_response(&agent, &asset.url, GithubResource::Artifact, deadline)?
            .ok_or("official pnpm artifact is unavailable")?;
    progress.set_download_total(download::archive_display_total(response.headers()));
    copy_verified(
        &mut response.body_mut().as_reader(),
        &asset,
        archive,
        progress,
        deadline,
    )
}

fn copy_verified(
    reader: &mut impl Read,
    asset: &Asset,
    archive: &Path,
    progress: &mut Progress<'_>,
    deadline: Instant,
) -> Result<String, String> {
    let mut output =
        File::create_new(archive).map_err(|error| format!("create pnpm archive: {error}"))?;
    let digest =
        download::copy_bounded_with_progress(reader, &mut output, asset.size, deadline, progress)?;
    if digest != asset.digest
        || output.metadata().map_err(|error| error.to_string())?.len() != asset.size
    {
        return Err(format!(
            "verify pnpm archive: SHA-256 or size mismatch (expected {}, received {digest})",
            asset.digest
        ));
    }
    output.sync_all().map_err(|error| error.to_string())?;
    Ok(digest)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn validate_digest(digest: &str) -> io::Result<()> {
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(invalid(
            "pnpm SHA-256 must contain 64 lowercase hexadecimal digits",
        ));
    }
    Ok(())
}

fn validate_payload(root: &Path, directory: &Path) -> io::Result<()> {
    real_directory(root, directory)?;
    let metadata = regular_file(root, &directory.join(crate::shim::executable_name("pnpm")))?;
    if metadata.len() == 0 {
        return Err(invalid("pnpm executable is empty"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(invalid("pnpm executable lacks executable permission"));
        }
    }
    Ok(())
}

pub(crate) fn extract_archive(
    root: &Path,
    archive: &Path,
    staging: &Path,
    version: Version,
    digest: &str,
) -> io::Result<()> {
    let distribution = Distribution::current(version).map_err(invalid)?;
    validate_digest(digest)?;
    regular_file(root, archive)?;
    if let Some(format) = distribution.format {
        crate::installation::extract_verified_pnpm(root, archive, staging, format)?;
    } else {
        real_directory(
            root,
            staging
                .parent()
                .ok_or_else(|| invalid("staging has no parent"))?,
        )?;
        fs::create_dir(staging)?;
        let executable = staging.join(crate::shim::executable_name("pnpm"));
        let mut output = File::create_new(&executable)?;
        io::copy(&mut File::open(archive)?, &mut output)?;
        output.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(executable, fs::Permissions::from_mode(0o755))?;
        }
    }
    validate_payload(root, staging)?;
    let text = format!(
        "verslot-install-v3\npnpm@{version}\n{}\n{digest}\n",
        distribution.filename
    );
    let mut receipt = File::create_new(staging.join(RECEIPT))?;
    receipt.write_all(text.as_bytes())?;
    receipt.sync_all()
}

pub(crate) fn validate_directory(root: &Path, directory: &Path, target: &Target) -> io::Result<()> {
    let distribution = Distribution::current(target.version).map_err(invalid)?;
    validate_payload(root, directory)?;
    let receipt = directory.join(RECEIPT);
    regular_file(root, &receipt)?;
    let mut bytes = Vec::new();
    File::open(receipt)?.take(1025).read_to_end(&mut bytes)?;
    if bytes.len() > 1024 {
        return Err(invalid("installation receipt exceeds 1024-byte limit"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| invalid("receipt is not UTF-8"))?;
    let fields: Vec<_> = text.split('\n').collect();
    if target.tool != Tool::Pnpm
        || fields.len() != 5
        || fields[0] != "verslot-install-v3"
        || fields[1] != target.to_string()
        || fields[2] != distribution.filename
        || !fields[4].is_empty()
    {
        return Err(invalid(
            "pnpm receipt format, target or platform artifact does not match",
        ));
    }
    validate_digest(fields[3])
}

#[cfg(test)]
pub(crate) mod tests;
