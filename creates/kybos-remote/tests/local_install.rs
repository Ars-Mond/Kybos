//! Installs a fake build from an HTTP server on the loopback interface: download, checksum, unpacking and the build marker.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread;

use kybos_core::library::read_marker;
use kybos_core::{Arch, ArchiveFormat, Artifact, Os, Target, Version};
use kybos_remote::{CancelToken, InstallRequest, ReleaseClient, RemoteError, folder_name, install};
use sha2::{Digest as _, Sha256};
use zip::write::SimpleFileOptions;

const ARCHIVE: &str = "blender-4.2.3-test.zip";

fn exe_name() -> &'static str {
    match Os::host() {
        Os::Windows => "blender.exe",
        Os::MacOs => "Blender.app/Contents/MacOS/Blender",
        Os::Linux => "blender",
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kybos-install-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_archive(dir: &std::path::Path) -> Vec<u8> {
    let path = dir.join(ARCHIVE);
    let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
    let options = SimpleFileOptions::default();
    writer
        .start_file(format!("blender-4.2.3-test/{}", exe_name()), options)
        .unwrap();
    writer.write_all(b"not really blender").unwrap();
    writer
        .start_file("blender-4.2.3-test/4.2/scripts/readme.txt", options)
        .unwrap();
    writer.write_all(b"resources").unwrap();
    writer.finish().unwrap();
    fs::read(path).unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// Serves `files` by exact path until the test process exits and returns the base URL.
fn serve(files: Vec<(String, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            respond(stream, &files);
        }
    });
    base
}

fn respond(mut stream: TcpStream, files: &[(String, Vec<u8>)]) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request = String::new();
    if reader.read_line(&mut request).is_err() {
        return;
    }
    loop {
        let mut header = String::new();
        match reader.read_line(&mut header) {
            Ok(0) | Err(_) => break,
            Ok(_) if header == "\r\n" => break,
            Ok(_) => {}
        }
    }
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    match files.iter().find(|(p, _)| p == path) {
        Some((_, body)) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
        None => {
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    }
}

fn request(base: &str, parent: PathBuf, size: usize) -> InstallRequest {
    InstallRequest {
        version: Version::new(4, 2, 3),
        artifact: Artifact {
            file_name: ARCHIVE.to_owned(),
            url: format!("{base}/{ARCHIVE}"),
            target: Target {
                os: Os::host(),
                arch: Arch::X64,
            },
            format: ArchiveFormat::Zip,
            size: u64::try_from(size).ok(),
            published: None,
        },
        checksum_url: Some(format!("{base}/blender-4.2.3.sha256")),
        parent_dir: parent,
    }
}

#[test]
fn installs_a_verified_archive() {
    let dir = temp_dir("ok");
    let archive = build_archive(&dir);
    let checksums = format!("{}  {ARCHIVE}\n", sha256_hex(&archive));
    let size = archive.len();
    let base = serve(vec![
        (format!("/{ARCHIVE}"), archive),
        ("/blender-4.2.3.sha256".to_owned(), checksums.into_bytes()),
    ]);
    let parent = dir.join("library");
    let request = request(&base, parent.clone(), size);
    let client = ReleaseClient::with_base_url(&base);
    let mut stages = Vec::new();

    let detected = install(&client, &request, &CancelToken::new(), &mut |p| {
        stages.push(p.stage)
    })
    .unwrap();

    let expected = parent.join(folder_name(request.version, request.artifact.target));
    assert_eq!(detected.path, expected);
    assert_eq!(detected.version, Version::new(4, 2, 3));
    assert!(expected.join(exe_name()).is_file());
    assert!(expected.join("4.2/scripts/readme.txt").is_file());
    let marker = read_marker(&expected).expect("marker written");
    assert_eq!(marker.version, request.version);
    assert!(stages.len() >= 3, "{stages:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rejects_an_archive_with_a_wrong_checksum() {
    let dir = temp_dir("mismatch");
    let archive = build_archive(&dir);
    let checksums = format!("{}  {ARCHIVE}\n", "0".repeat(64));
    let size = archive.len();
    let base = serve(vec![
        (format!("/{ARCHIVE}"), archive),
        ("/blender-4.2.3.sha256".to_owned(), checksums.into_bytes()),
    ]);
    let parent = dir.join("library");
    let request = request(&base, parent.clone(), size);
    let client = ReleaseClient::with_base_url(&base);

    let err = install(&client, &request, &CancelToken::new(), &mut |_| {}).unwrap_err();

    assert!(matches!(err, RemoteError::ChecksumMismatch { .. }), "{err}");
    assert!(
        !parent
            .join(folder_name(request.version, request.artifact.target))
            .exists()
    );
    fs::remove_dir_all(dir).unwrap();
}
