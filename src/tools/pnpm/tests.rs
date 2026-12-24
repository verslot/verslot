use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;
use sha2::{Digest, Sha256};

use super::*;

fn target(version: &str) -> Target {
    format!("pnpm@{version}").parse().unwrap()
}

fn sha256_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn metadata(version: &str, bytes: &[u8]) -> Value {
    let version = target(version).version;
    let distribution = Distribution::current(version).unwrap();
    json!({
        "tag_name": format!("v{version}"), "draft": false, "prerelease": false,
        "assets": [{
            "name": distribution.filename, "state": "uploaded", "size": bytes.len(),
            "browser_download_url": format!("{DOWNLOADS}/v{version}/{}", distribution.filename),
            "digest": format!("sha256:{}", sha256_digest(bytes))
        }]
    })
}

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "verslot-pnpm-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        Self(fs::canonicalize(directory).unwrap())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(
            self.0.parent(),
            Some(fs::canonicalize(std::env::temp_dir()).unwrap().as_path())
        );
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn archive_entries(entries: &[(&str, &[u8])], link: bool) -> Vec<u8> {
    #[cfg(windows)]
    {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            writer
                .start_file(
                    *name,
                    zip::write::SimpleFileOptions::default().unix_permissions(0o755),
                )
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        if link {
            writer
                .add_symlink(
                    "dist/link",
                    "../pnpm",
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
        }
        writer.finish().unwrap().into_inner()
    }
    #[cfg(unix)]
    {
        let mut writer = tar::Builder::new(Vec::new());
        for (name, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            header.set_mode(0o755);
            header.set_size(bytes.len() as u64);
            header.set_cksum();
            writer.append(&header, Cursor::new(bytes)).unwrap();
        }
        if link {
            let mut header = tar::Header::new_gnu();
            header.set_path("dist/link").unwrap();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_link_name("../pnpm").unwrap();
            header.set_size(0);
            header.set_cksum();
            writer.append(&header, io::empty()).unwrap();
        }
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&writer.into_inner().unwrap()).unwrap();
        encoder.finish().unwrap()
    }
}

pub(crate) fn archive_fixture(version: Version) -> Vec<u8> {
    if version.major == 10 {
        return b"offline standalone pnpm".to_vec();
    }
    archive_entries(
        &[
            (
                &crate::shim::executable_name("pnpm"),
                b"offline standalone pnpm",
            ),
            ("dist/worker.js", b"official runtime resources"),
            ("dist/node-gyp-bin/node-gyp", b"native build helper"),
        ],
        false,
    )
}

#[test]
fn platform_artifact_names_follow_each_official_distribution_generation() {
    for (os, arch, environment, old, new) in [
        (
            "windows",
            "x86_64",
            "",
            "pnpm-win-x64.exe",
            "pnpm-win32-x64.zip",
        ),
        (
            "windows",
            "aarch64",
            "",
            "pnpm-win-arm64.exe",
            "pnpm-win32-arm64.zip",
        ),
        (
            "macos",
            "x86_64",
            "",
            "pnpm-macos-x64",
            "pnpm-darwin-x64.tar.gz",
        ),
        (
            "macos",
            "aarch64",
            "",
            "pnpm-macos-arm64",
            "pnpm-darwin-arm64.tar.gz",
        ),
        (
            "linux",
            "x86_64",
            "gnu",
            "pnpm-linux-x64",
            "pnpm-linux-x64.tar.gz",
        ),
        (
            "linux",
            "aarch64",
            "gnu",
            "pnpm-linux-arm64",
            "pnpm-linux-arm64.tar.gz",
        ),
    ] {
        for (version, expected) in [
            ("10.12.1", old),
            ("11.28.13", new),
            ("12.26.0", new),
            ("13.0.0", new),
        ] {
            assert_eq!(
                Distribution::for_platform(target(version).version, os, arch, environment)
                    .unwrap()
                    .filename,
                expected
            );
        }
    }
    for (version, os, arch, environment) in [
        ("9.0.0", "linux", "x86_64", "gnu"),
        ("12.0.0", "linux", "x86_64", "musl"),
        ("12.0.0", "windows", "x86", ""),
        ("12.0.0", "freebsd", "x86_64", ""),
    ] {
        assert!(
            Distribution::for_platform(target(version).version, os, arch, environment).is_err()
        );
    }
}

#[test]
fn latest_discovery_requires_a_supported_stable_published_release_tag() {
    for version in ["10.12.1", "11.28.13", "12.28.0", "13.0.0"] {
        let release = json!({
            "tag_name":format!("v{version}"),"draft":false,"prerelease":false
        });
        assert_eq!(release_version(&release).unwrap(), target(version).version);
    }
    let published = json!({"tag_name":"v12.28.0","draft":false,"prerelease":false});
    for (field, value) in [
        ("draft", json!(true)),
        ("draft", Value::Null),
        ("prerelease", json!(true)),
        ("prerelease", Value::Null),
        ("tag_name", Value::Null),
        ("tag_name", json!(12)),
        ("tag_name", json!("v9.15.9")),
        ("tag_name", json!("v10.12.0")),
        ("tag_name", json!("v12.28.0-rc.1")),
        ("tag_name", json!("v12.28.0+build")),
        ("tag_name", json!("v12.028.0")),
        ("tag_name", json!("12.28.0")),
        ("tag_name", json!("../../outside")),
    ] {
        let mut invalid = published.clone();
        invalid[field] = value;
        assert!(release_version(&invalid).is_err(), "{invalid}");
    }
}

#[test]
fn asset_metadata_binds_the_release_platform_url_size_and_sha256() {
    let version = target("12.26.0").version;
    let distribution = Distribution::current(version).unwrap();
    for field in [
        "tag",
        "draft",
        "prerelease",
        "name",
        "state",
        "url",
        "missing",
        "algorithm",
        "short",
        "hex",
        "size",
        "oversize",
        "duplicate",
    ] {
        let mut value = metadata("12.26.0", b"pnpm");
        match field {
            "tag" => value["tag_name"] = json!("v12.26.1"),
            "draft" => value["draft"] = json!(true),
            "prerelease" => value["prerelease"] = json!(true),
            "name" => value["assets"][0]["name"] = json!("other-platform"),
            "state" => value["assets"][0]["state"] = json!("new"),
            "url" => {
                value["assets"][0]["browser_download_url"] =
                    json!("https://github.com/attacker/pnpm/releases/download/v12.26.0/pnpm")
            }
            "missing" => value["assets"][0]["digest"] = Value::Null,
            "algorithm" => {
                value["assets"][0]["digest"] = json!(format!("sha512:{}", "a".repeat(64)))
            }
            "short" => value["assets"][0]["digest"] = json!("sha256:abcd"),
            "hex" => value["assets"][0]["digest"] = json!(format!("sha256:{}", "G".repeat(64))),
            "size" => value["assets"][0]["size"] = json!(0),
            "oversize" => value["assets"][0]["size"] = json!(ARCHIVE_LIMIT + 1),
            "duplicate" => {
                let asset = value["assets"][0].clone();
                value["assets"].as_array_mut().unwrap().push(asset);
            }
            _ => unreachable!(),
        }
        assert!(
            select_asset(&value, version, &distribution).is_err(),
            "{field}"
        );
    }
    select_asset(&metadata("12.26.0", b"pnpm"), version, &distribution).unwrap();
}

#[test]
fn compressed_metadata_preserves_json_and_checks_decoded_size_crc_and_deadline() {
    let value = Value::Array(vec![metadata("12.26.0", b"pnpm"); 100]);
    let bytes = value.to_string().into_bytes();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&bytes).unwrap();
    let compressed = encoder.finish().unwrap();
    assert!(compressed.len() < bytes.len());
    let deadline = Instant::now() + Duration::from_secs(5);
    for (body, encoding) in [
        (bytes.as_slice(), "identity"),
        (bytes.as_slice(), "Identity"),
        (compressed.as_slice(), "gzip"),
        (compressed.as_slice(), "GZIP"),
    ] {
        let decoded = parse_metadata_body(body, encoding, bytes.len() as u64, deadline).unwrap();
        assert_eq!(decoded, value);
    }
    assert!(parse_metadata_body(&compressed, "gzip", bytes.len() as u64 - 1, deadline).is_err());
    assert!(
        parse_metadata_body(
            &compressed,
            "gzip",
            METADATA_LIMIT,
            Instant::now() - Duration::from_secs(1)
        )
        .is_err()
    );
    assert!(
        parse_metadata_body(
            &compressed[..compressed.len() - 4],
            "gzip",
            METADATA_LIMIT,
            deadline
        )
        .is_err()
    );
    let mut corrupt = compressed.clone();
    let crc = corrupt.len() - 8;
    corrupt[crc] ^= 1;
    assert!(parse_metadata_body(&corrupt, "gzip", METADATA_LIMIT, deadline).is_err());
    assert!(parse_metadata_body(&bytes, "br", METADATA_LIMIT, deadline).is_err());
}

#[test]
fn verified_streams_preserve_exclusive_files_and_reject_tampering_or_truncation() {
    for bytes in [b"pnpm".as_slice(), b"evil", b"pn"] {
        let fixture = Fixture::new();
        let version = target("12.26.0").version;
        let asset = select_asset(
            &metadata("12.26.0", b"pnpm"),
            version,
            &Distribution::current(version).unwrap(),
        )
        .unwrap();
        let archive = fixture.0.join("archive");
        let result = copy_verified(
            &mut Cursor::new(bytes),
            &asset,
            &archive,
            &mut Progress::Silent,
            Instant::now() + Duration::from_secs(5),
        );
        assert_eq!(result.is_ok(), bytes == b"pnpm");
        assert!(!fixture.0.join("staging").exists());
        let saved = fs::read(&archive).unwrap();
        assert!(
            copy_verified(
                &mut Cursor::new(b"pnpm"),
                &asset,
                &archive,
                &mut Progress::Silent,
                Instant::now() + Duration::from_secs(5)
            )
            .is_err()
        );
        assert_eq!(fs::read(archive).unwrap(), saved);
    }
}

#[test]
fn standalone_installs_keep_runtime_resources_without_executing_node() {
    for version in ["10.12.1", "11.28.13", "12.26.0", "13.0.0"] {
        let fixture = Fixture::new();
        let target = target(version);
        let bytes = archive_fixture(target.version);
        let archive = fixture.0.join("archive");
        fs::write(&archive, &bytes).unwrap();
        let staging = fixture.0.join("staging");
        let digest = sha256_digest(&bytes);
        extract_archive(&fixture.0, &archive, &staging, target.version, &digest).unwrap();
        validate_directory(&fixture.0, &staging, &target).unwrap();
        assert_eq!(
            fs::read(staging.join(crate::shim::executable_name("pnpm"))).unwrap(),
            b"offline standalone pnpm"
        );
        if target.version.major >= 11 {
            assert_eq!(
                fs::read(staging.join("dist/worker.js")).unwrap(),
                b"official runtime resources"
            );
        }
        assert!(!fixture.0.join("installs/node").exists());
        fs::write(
            staging.join(RECEIPT),
            format!("verslot-install-v3\nyarn@{version}\nwrong-platform\n{digest}\n"),
        )
        .unwrap();
        assert!(validate_directory(&fixture.0, &staging, &target).is_err());
    }
}

#[test]
fn flat_archives_reject_traversal_reserved_receipts_and_links() {
    let executable = crate::shim::executable_name("pnpm");
    for (name, link) in [
        ("../escaped", false),
        ("/escaped", false),
        ("dist/../escaped", false),
        ("C:/escaped", false),
        (".verslot-install", false),
        ("dist/link", true),
    ] {
        let fixture = Fixture::new();
        let archive = fixture.0.join("archive");
        let entries = if link {
            vec![(executable.as_str(), b"pnpm".as_slice())]
        } else {
            vec![
                (executable.as_str(), b"pnpm".as_slice()),
                (name, b"unsafe".as_slice()),
            ]
        };
        fs::write(&archive, archive_entries(&entries, link)).unwrap();
        let staging = fixture.0.join("staging");
        assert!(
            extract_archive(
                &fixture.0,
                &archive,
                &staging,
                target("12.26.0").version,
                &"a".repeat(64)
            )
            .is_err(),
            "{name}"
        );
        assert!(!fixture.0.join("escaped").exists());
        assert!(!staging.join(RECEIPT).exists());
    }
}

#[test]
fn missing_or_empty_executables_do_not_create_installation_receipts() {
    for version in ["10.26.1", "12.26.0"] {
        let fixture = Fixture::new();
        let archive = fixture.0.join("archive");
        let bytes = if version.starts_with("10.") {
            Vec::new()
        } else {
            archive_entries(&[("dist/worker.js", b"worker")], false)
        };
        fs::write(&archive, bytes).unwrap();
        let staging = fixture.0.join("staging");
        assert!(
            extract_archive(
                &fixture.0,
                &archive,
                &staging,
                target(version).version,
                &"a".repeat(64)
            )
            .is_err()
        );
        assert!(!staging.join(RECEIPT).exists());
    }
}

fn hard_link_archive(link_target: &str) -> Vec<u8> {
    let mut writer = tar::Builder::new(Vec::new());
    let mut original = tar::Header::new_gnu();
    original.set_mode(0o644);
    original.set_size(8);
    original.set_cksum();
    writer
        .append_data(&mut original, "dist/original", Cursor::new(b"resource"))
        .unwrap();
    let mut link = tar::Header::new_gnu();
    link.set_path("dist/copy").unwrap();
    link.set_link_name(link_target).unwrap();
    link.set_entry_type(tar::EntryType::Link);
    link.set_mode(0o644);
    link.set_size(0);
    link.set_cksum();
    writer.append(&link, io::empty()).unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&writer.into_inner().unwrap()).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn official_tar_hard_links_become_independent_regular_files() {
    let fixture = Fixture::new();
    let archive = fixture.0.join("archive");
    fs::write(&archive, hard_link_archive("dist/original")).unwrap();
    let staging = fixture.0.join("staging");
    crate::installation::extract_verified_pnpm(
        &fixture.0,
        &archive,
        &staging,
        ArchiveFormat::TarGz,
    )
    .unwrap();
    assert_eq!(fs::read(staging.join("dist/copy")).unwrap(), b"resource");
    fs::write(staging.join("dist/copy"), b"changed").unwrap();
    assert_eq!(
        fs::read(staging.join("dist/original")).unwrap(),
        b"resource"
    );
}

#[test]
fn tar_hard_links_cannot_escape_or_reference_directories_or_unwritten_targets() {
    for target in [
        "../outside",
        "/outside",
        "C:/outside",
        "dist",
        "dist/later",
        "dist/copy",
        ".verslot-install",
    ] {
        let fixture = Fixture::new();
        let archive = fixture.0.join("archive");
        fs::write(&archive, hard_link_archive(target)).unwrap();
        let staging = fixture.0.join("staging");
        assert!(
            crate::installation::extract_verified_pnpm(
                &fixture.0,
                &archive,
                &staging,
                ArchiveFormat::TarGz
            )
            .is_err(),
            "{target}"
        );
        assert!(!staging.join("dist/copy").exists());
    }
}
