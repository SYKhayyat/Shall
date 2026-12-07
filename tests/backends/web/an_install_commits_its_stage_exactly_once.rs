use super::*;
use std::io::{BufRead, BufReader, Write};

/// Serves `body` for every request until the test ends; HEAD gets the headers alone.
fn serve(body: Vec<u8>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut conn) = conn else { return };
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            conn.write_all(head.as_bytes()).unwrap();
            if !request.starts_with("HEAD") {
                conn.write_all(&body).unwrap();
            }
        }
    });
    format!("http://{addr}")
}

fn tarball() -> Vec<u8> {
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        let mut header = tar::Header::new_gnu();
        header.set_size(15);
        header.set_mode(0o755);
        builder
            .append_data(&mut header, "tool/bin/tool", &b"#!/bin/sh\ntrue\n"[..])
            .unwrap();
        builder.finish().unwrap();
    }
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&tar_bytes).unwrap();
    e.finish().unwrap()
}

/// The install swapped its stage into place, and then — unless `@download_only` — swapped
/// the *same* stage path a second time. The first swap had consumed it, so every ordinary
/// install of a `web:` resource failed after deploying, and left `.retired` and stage trees
/// beside the install for every early return.
#[tokio::test]
async fn an_install_commits_its_stage_exactly_once() {
    use sha2::Digest;
    let cases: [(&str, Vec<u8>, bool); 4] = [
        ("tool", b"#!/bin/sh\ntrue\n".to_vec(), false),
        ("tool.tar.gz", tarball(), false),
        ("tool", b"#!/bin/sh\ntrue\n".to_vec(), true),
        ("tool.tar.gz", tarball(), true),
    ];
    for (file, body, download_only) in cases {
        let (web, _mock, _tmp) = backend("once");
        let sha = hex::encode(sha2::Sha256::digest(&body));
        let url = format!("{}/{file}", serve(body));
        let mut spec = PackageSpec {
            name: url.clone(),
            backend: "web".into(),
            options: Default::default(),
            requires: vec![],
            present: true,
        };
        spec.options.set("allow_http", "true");
        spec.options.set("sha256", &sha);
        if download_only {
            spec.options.set("download_only", "true");
        }
        let what = format!("{file} (download_only={download_only})");

        for round in ["first", "again"] {
            web.install(std::slice::from_ref(&spec), false)
                .await
                .unwrap_or_else(|e| panic!("{what}, {round} install: {e}"));
        }

        let state = web.core.load_state().await.unwrap();
        let entry = state
            .get(&url)
            .unwrap_or_else(|| panic!("{what}: not recorded"));
        let installed = PathBuf::from(&entry.local_path);
        assert!(installed.is_dir(), "{what}: {installed:?} is not there");
        let leftovers: Vec<String> = std::fs::read_dir(installed.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".stage-") || n.contains(".retired"))
            .collect();
        assert!(leftovers.is_empty(), "{what}: left {leftovers:?}");
        assert_eq!(entry.bin_link.is_some(), !download_only, "{what}: bin_link");
    }
}
