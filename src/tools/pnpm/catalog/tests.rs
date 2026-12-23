use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::thread;

use serde_json::json;

use super::*;

fn versions(names: &[&str]) -> Vec<Version> {
    names
        .iter()
        .map(|name| parse_supported_version(name).unwrap())
        .collect()
}

fn catalog() -> Value {
    json!({"name":"pnpm","versions":{
        "10.11.1":{"name":"pnpm","version":"10.11.1"},
        "10.12.0":{"name":"pnpm","version":"10.12.0"},
        "10.12.1":{"name":"pnpm","version":"10.12.1"},
        "12.9.0":{"name":"pnpm","version":"12.9.0"},
        "12.10.0":{"name":"pnpm","version":"12.10.0"},
        "12.11.0-beta":{"name":"pnpm","version":"12.11.0-beta"},
        "012.12.0":{"name":"pnpm","version":"012.12.0"},
        "12.12.0+build":{"name":"pnpm","version":"12.12.0+build"},
        "13.0.0":{"name":"pnpm","version":"13.0.0"},
        "9.0.0":{"name":"pnpm","version":"9.0.0"},
        "11.28.13":{"name":"other","version":"11.28.13"},
        "11.29.0":{"name":"pnpm","version":"11.29.1"}
    }})
}

#[test]
fn discovery_lists_supported_official_versions_without_requiring_installation_assets() {
    let listed = parse_catalog(&catalog()).unwrap();
    assert_eq!(
        listed,
        versions(&["10.12.1", "12.9.0", "12.10.0", "13.0.0"])
    );
    let version = listed[0];
    let distribution = super::super::Distribution::current(version).unwrap();
    let unverified = json!({"tag_name":"v10.12.1","draft":false,"prerelease":false,"assets":[{
        "name":distribution.filename,"state":"uploaded","size":4,
        "browser_download_url":format!("{}/v10.12.1/{}",super::super::DOWNLOADS,distribution.filename),
        "digest":null
    }]});
    assert!(super::super::select_asset(&unverified, version, &distribution).is_err());
    assert!(parse_catalog(&json!({"name":"other","versions":{}})).is_err());
    assert!(parse_catalog(&json!({"name":"pnpm"})).is_err());
}

#[test]
fn repeated_queries_fetch_compressed_catalog_updates_and_report_network_failures() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/pnpm", listener.local_addr().unwrap());
    let mut updated = catalog();
    updated["versions"]["12.11.0"] = json!({"name":"pnpm","version":"12.11.0"});
    let server = thread::spawn(move || {
        for (path, metadata) in [
            ("/pnpm", Some(catalog())),
            ("/pnpm", Some(updated)),
            ("/pnpm", None),
        ] {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline);
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                assert_eq!(socket.read(&mut byte).unwrap(), 1);
                request.push(byte[0]);
                assert!(request.len() < 8192);
            }
            let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(request.starts_with(&format!("get {path} http/1.1\r\n")));
            assert!(request.contains("accept: application/vnd.npm.install-v1+json"));
            assert!(request.contains("accept-encoding: gzip"));
            if let Some(metadata) = metadata {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(metadata.to_string().as_bytes()).unwrap();
                let compressed = encoder.finish().unwrap();
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",compressed.len()).unwrap();
                socket.write_all(&compressed).unwrap();
            } else {
                socket
                    .write_all(b"HTTP/1.1 503 unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .unwrap();
            }
        }
    });
    let agent = crate::download::tests::local_agent();
    assert_eq!(
        parse_catalog(&fetch_metadata(&agent, &url).unwrap()).unwrap(),
        versions(&["10.12.1", "12.9.0", "12.10.0", "13.0.0"])
    );
    assert_eq!(
        parse_catalog(&fetch_metadata(&agent, &url).unwrap()).unwrap(),
        versions(&["10.12.1", "12.9.0", "12.10.0", "12.11.0", "13.0.0"])
    );
    assert!(fetch_metadata(&agent, &url).unwrap_err().contains("503"));
    server.join().unwrap();
}
