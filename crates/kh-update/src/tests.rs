use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};

use ring::signature::{Ed25519KeyPair, KeyPair};

use super::*;

const INSTALLER: &[u8] = b"an invented installer";
const STICK_FILE: &str = "Kola-Hub-0.3.0-setup.exe";
const PLATFORM: &str = "windows-x64";

fn key() -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[7; 32]).expect("seed")
}

fn signed(payload: &str, key: &Ed25519KeyPair) -> Vec<u8> {
    let signature = STANDARD.encode(key.sign(payload.as_bytes()));
    serde_json::json!({ "payload": payload, "signature": signature })
        .to_string()
        .into_bytes()
}

fn payload(version: &str, url: &str, file: &[u8]) -> String {
    let sha256 = hex(&Sha256::digest(INSTALLER));
    serde_json::json!({
        "product": "kola-hub",
        "version": version,
        "notes": "Invented notes",
        "files": { PLATFORM: { "url": url, "sha256": sha256, "size": file.len() } },
    })
    .to_string()
}

/// A web server on this computer that answers `/feed` and `/file`, and records the requests.
struct Server {
    base: String,
    hits: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<String>>>,
}

fn serve(answer: impl Fn(&str, &str) -> Vec<u8> + Send + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("address"));
    let hits = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (count, seen, root) = (Arc::clone(&hits), Arc::clone(&requests), base.clone());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(stream.try_clone().expect("clone")).lines();
            let mut request = String::new();
            while let Some(Ok(line)) = lines.next() {
                if line.is_empty() {
                    break;
                }
                request.push_str(&line);
                request.push('\n');
            }
            count.fetch_add(1, Ordering::SeqCst);
            let path = request.split_whitespace().nth(1).unwrap_or("").to_owned();
            seen.lock().expect("lock").push(request);
            let body = answer(&path, &root);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    Server {
        base,
        hits,
        requests,
    }
}

fn updater(folder: &Path, feed_url: String, current: &str) -> Updater {
    let source = Source {
        feed_url,
        public_key: key().public_key().as_ref().to_vec(),
        https_only: false,
    };
    Updater::with_source(folder.to_path_buf(), current, Some(source), Some(PLATFORM))
}

fn good_server(version: &'static str, served: &'static [u8]) -> Server {
    serve(move |path, root| match path {
        "/feed" => signed(
            &payload(version, &format!("{root}/file"), INSTALLER),
            &key(),
        ),
        _ => served.to_vec(),
    })
}

#[test]
fn a_newer_version_is_offered_downloaded_checked_and_kept() {
    let server = good_server("0.3.0", INSTALLER);
    let folder = tempfile::tempdir().expect("folder");
    let app = updater(folder.path(), format!("{}/feed", server.base), "0.2.0");
    let offer = app.check(false).expect("check").offer.expect("offer");
    assert_eq!((offer.version.as_str(), offer.downloaded), ("0.3.0", false));
    assert_eq!(app.ready(), Err(Error::Nothing));
    let offer = app.download().expect("download").offer.expect("offer");
    assert!(offer.downloaded);
    let file = app.ready().expect("ready");
    assert_eq!(fs::read(&file).expect("read"), INSTALLER);

    // A change after the download is caught before anything runs.
    fs::write(&file, b"an invented intruder!").expect("tamper");
    assert_eq!(app.ready(), Err(Error::Nothing));
}

#[test]
fn a_request_carries_only_the_app_name_and_version() {
    let server = good_server("0.3.0", INSTALLER);
    let folder = tempfile::tempdir().expect("folder");
    let app = updater(folder.path(), format!("{}/feed", server.base), "0.2.0");
    app.check(true).expect("check");
    let requests = server.requests.lock().expect("lock");
    let sent = requests.first().expect("one").to_ascii_lowercase();
    assert!(sent.starts_with("get /feed http/1.1\n"));
    assert!(sent.contains("user-agent: kolahub/0.2.0\n"));
    for line in sent.lines().skip(1) {
        let name = line.split(':').next().unwrap_or("");
        assert!(
            ["host", "user-agent", "accept", "accept-encoding"].contains(&name),
            "unexpected header {name}"
        );
    }
}

#[test]
fn a_recent_answer_is_reused_and_still_known_when_offline() {
    let server = good_server("0.3.0", INSTALLER);
    let folder = tempfile::tempdir().expect("folder");
    let app = updater(folder.path(), format!("{}/feed", server.base), "0.2.0");
    app.check(false).expect("first");
    app.check(false).expect("second");
    assert_eq!(server.hits.load(Ordering::SeqCst), 1);
    app.check(true).expect("asked");
    assert_eq!(server.hits.load(Ordering::SeqCst), 2);

    let offline = updater(folder.path(), "http://127.0.0.1:9/feed".into(), "0.2.0");
    assert_eq!(offline.check(true), Err(Error::Unreachable));
    assert!(offline.status().offer.is_some());
}

#[test]
fn the_same_or_an_older_version_is_not_offered_and_old_installers_go() {
    let server = good_server("0.3.0", INSTALLER);
    let folder = tempfile::tempdir().expect("folder");
    let url = format!("{}/feed", server.base);
    let before = updater(folder.path(), url.clone(), "0.2.0");
    before.check(false).expect("check");
    before.download().expect("download");
    let file = before.ready().expect("ready");

    let after = updater(folder.path(), url, "0.3.0");
    assert_eq!(after.check(false).expect("check").offer, None);
    assert!(!file.exists());
}

#[test]
fn a_list_signed_by_someone_else_or_changed_is_ignored() {
    let stranger = Ed25519KeyPair::from_seed_unchecked(&[9; 32]).expect("seed");
    let good = payload("0.3.0", "https://example.com/file", INSTALLER);
    let altered = String::from_utf8(signed(&good, &key()))
        .expect("text")
        .replace("0.3.0", "9.9.9")
        .into_bytes();
    let wrong_product = good.replace("kola-hub", "another-app");
    let huge = vec![b' '; MAX_FEED_BYTES as usize + 1];
    for bad in [
        signed(&good, &stranger),
        altered,
        signed(&wrong_product, &key()),
        b"<html>not the list</html>".to_vec(),
        huge,
    ] {
        let server = serve(move |_, _| bad.clone());
        let folder = tempfile::tempdir().expect("folder");
        let app = updater(folder.path(), format!("{}/feed", server.base), "0.2.0");
        assert_eq!(app.check(true), Err(Error::Rejected));
        assert_eq!(app.status().offer, None);
    }
}

#[test]
fn a_download_that_differs_from_the_list_is_not_kept() {
    for served in [
        b"an invented installeR".as_slice(),
        b"short",
        b"an invented installer and more",
    ] {
        let server = good_server("0.3.0", served);
        let folder = tempfile::tempdir().expect("folder");
        let app = updater(folder.path(), format!("{}/feed", server.base), "0.2.0");
        app.check(true).expect("check");
        assert_eq!(app.download(), Err(Error::Damaged));
        assert_eq!(app.ready(), Err(Error::Nothing));
        assert_eq!(fs::read_dir(folder.path()).expect("dir").count(), 1);
    }
}

#[test]
fn checking_during_a_download_leaves_its_file_alone() {
    let server = good_server("0.3.0", INSTALLER);
    let folder = tempfile::tempdir().expect("folder");
    let app = updater(folder.path(), format!("{}/feed", server.base), "0.2.0");
    app.check(true).expect("check");
    let part = folder.path().join(format!("0.3.0{PART_SUFFIX}"));
    fs::write(&part, b"half").expect("part");
    let running = app.downloading.lock().expect("lock");
    app.check(true).expect("check again");
    assert!(part.exists());
    drop(running);
    app.check(true).expect("idle check");
    assert!(!part.exists());
}

#[test]
fn only_https_is_used_by_a_released_build() {
    let server = good_server("0.3.0", INSTALLER);
    let folder = tempfile::tempdir().expect("folder");
    let mut app = updater(folder.path(), format!("{}/feed", server.base), "0.2.0");
    app.source.as_mut().expect("source").https_only = true;
    assert_eq!(app.check(true), Err(Error::Unreachable));
    assert_eq!(server.hits.load(Ordering::SeqCst), 0);
}

#[test]
fn a_list_written_by_the_release_script_is_accepted() {
    let key = STANDARD
        .decode(include_str!("../fixtures/public-key.txt").trim())
        .expect("key");
    let bytes = include_bytes!("../fixtures/update.json");
    for platform in ["windows-x64", "macos-arm64"] {
        let release = feed::open(bytes, &key, platform)
            .expect("signature")
            .expect("file");
        assert_eq!(release.version_text, "9.0.0");
        assert!(release.url.starts_with("https://example.com/files/"));
    }
}

/// The other tests use plain HTTP on this computer. This one proves the real, encrypted path works.
#[test]
#[ignore = "uses the internet. The installer workflow runs it on Windows and macOS"]
fn the_computer_can_read_a_release_over_https() {
    let url = "https://github.com/kolaborateplatform/kola-hub/releases/download/v0.2.0/SHA256SUMS";
    let source = Source {
        feed_url: url.to_owned(),
        public_key: Vec::new(),
        https_only: true,
    };
    let bytes = fetch(&source, "0.0.0", url).expect("answer");
    assert!(String::from_utf8_lossy(&bytes).contains("Kola-Hub_0.2.0"));
}

#[test]
fn a_build_with_no_source_never_asks() {
    let folder = tempfile::tempdir().expect("folder");
    let app = Updater::with_source(folder.path().to_path_buf(), "0.2.0", None, Some(PLATFORM));
    assert_eq!(app.check(true), Err(Error::Unsupported));
    assert!(!app.status().supported);
}

/// An `update/` folder as the stick maker writes it. `url_name` and `signer` let a test break it.
fn stick(url_name: &str, signer: &Ed25519KeyPair, file: Option<&[u8]>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("stick");
    let url = format!("https://example.test/dl/{url_name}");
    fs::write(
        dir.path().join("update.json"),
        signed(&payload("0.3.0", &url, INSTALLER), signer),
    )
    .expect("list");
    if let Some(bytes) = file {
        fs::write(dir.path().join(STICK_FILE), bytes).expect("installer");
    }
    dir
}

fn offline(folder: &Path, current: &str) -> Updater {
    updater(folder, "http://127.0.0.1:1/never".to_owned(), current)
}

#[test]
fn a_stick_update_is_copied_checked_and_ready_without_the_network() {
    let stick = stick(STICK_FILE, &key(), Some(INSTALLER));
    let folder = tempfile::tempdir().expect("folder");
    let app = offline(folder.path(), "0.2.0");
    let status = app
        .from_stick(&stick.path().join("update.json"))
        .expect("stick");
    assert!(status.offer.expect("offer").downloaded);
    let file = app.ready().expect("ready");
    assert_eq!(fs::read(file).expect("read"), INSTALLER);
}

#[test]
fn a_stick_list_with_the_wrong_signature_is_refused() {
    let other = Ed25519KeyPair::from_seed_unchecked(&[9; 32]).expect("seed");
    let stick = stick(STICK_FILE, &other, Some(INSTALLER));
    let folder = tempfile::tempdir().expect("folder");
    let app = offline(folder.path(), "0.2.0");
    let result = app.from_stick(&stick.path().join("update.json"));
    assert_eq!(result, Err(Error::Rejected));
    assert_eq!(app.ready(), Err(Error::Nothing));
}

#[test]
fn a_stick_with_the_same_or_older_version_is_refused() {
    let stick = stick(STICK_FILE, &key(), Some(INSTALLER));
    let folder = tempfile::tempdir().expect("folder");
    for current in ["0.3.0", "0.4.0"] {
        let app = offline(folder.path(), current);
        let result = app.from_stick(&stick.path().join("update.json"));
        assert_eq!(result, Err(Error::NotNewer), "{current}");
    }
}

#[test]
fn a_damaged_or_missing_stick_installer_is_refused_and_leaves_nothing() {
    let folder = tempfile::tempdir().expect("folder");
    let app = offline(folder.path(), "0.2.0");
    let cases: [(Option<&[u8]>, Error); 3] = [
        (Some(b"an invented intruder"), Error::Damaged),
        (Some(b"an invented installer plus more"), Error::Damaged),
        (None, Error::Missing),
    ];
    for (file, expected) in cases {
        let stick = stick(STICK_FILE, &key(), file);
        let result = app.from_stick(&stick.path().join("update.json"));
        assert_eq!(result, Err(expected));
    }
    assert_eq!(app.ready(), Err(Error::Nothing));
    assert_eq!(fs::read_dir(folder.path()).expect("read").count(), 0);
}

#[test]
fn a_path_trick_in_the_stick_address_is_refused() {
    let folder = tempfile::tempdir().expect("folder");
    let app = offline(folder.path(), "0.2.0");
    for name in [
        "..%2Fsecret.exe",
        "..",
        "%2e%2e",
        "a%5Cb.exe",
        "C%3Ax.exe",
        "",
    ] {
        let stick = stick(name, &key(), Some(INSTALLER));
        let result = app.from_stick(&stick.path().join("update.json"));
        assert_eq!(result, Err(Error::Rejected), "{name}");
    }
}

#[test]
fn the_installer_runs_by_itself_only_when_no_second_copy_can_exist() {
    assert_eq!(crate::update_args(true), ["/UPDATE", "/P", "/R"]);
    assert_eq!(crate::update_args(false), ["/UPDATE"]);
}

#[cfg(unix)]
#[test]
fn a_linked_installer_on_the_stick_is_refused() {
    let real = tempfile::tempdir().expect("real");
    fs::write(real.path().join(STICK_FILE), INSTALLER).expect("installer");
    let stick = stick(STICK_FILE, &key(), None);
    std::os::unix::fs::symlink(real.path().join(STICK_FILE), stick.path().join(STICK_FILE))
        .expect("link");
    let folder = tempfile::tempdir().expect("folder");
    let app = offline(folder.path(), "0.2.0");
    let result = app.from_stick(&stick.path().join("update.json"));
    assert_eq!(result, Err(Error::Missing));
}
