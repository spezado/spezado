// SPDX-License-Identifier: AGPL-3.0-or-later
//! The programs read a receipt in a process of its own: themselves, started again for that file.

use std::process::{Command, Stdio};

const SPEZADO: &str = env!("CARGO_BIN_EXE_spezado");
#[cfg(feature = "tray")]
const TRAY: &str = env!("CARGO_BIN_EXE_spezado-tray");

/// Started for a file, a program does nothing else: it reads no command line – that would end with 2 and say why.
#[test]
fn a_program_started_for_a_file_reads_no_command_line() {
    let programs = [
        SPEZADO,
        #[cfg(feature = "tray")]
        TRAY,
    ];
    for program in programs {
        let ended = Command::new(program).arg("--work-apart").stdin(Stdio::null()).output().unwrap();
        assert_eq!(ended.status.code(), Some(1), "{program}: there was no file");
        assert!(ended.stderr.is_empty(), "{program}: {}", String::from_utf8_lossy(&ended.stderr));
    }
}

/// While a server reads. Where processes are listed by `ps`: not on Windows.
#[cfg(unix)]
mod serving {
    use std::{
        io::{Read, Write},
        net::{Ipv4Addr, TcpListener, TcpStream},
        path::PathBuf,
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };

    use serde_json::{Value, json};

    use super::SPEZADO;
    #[cfg(feature = "tray")]
    use super::TRAY;

    /// A picture of the synthetic receipt of a made-up shop.
    const PHOTO: &[u8] = include_bytes!("../../spezado-receipts/tests/data/receipt.jpg");
    const CODE: &str = "0123456789abcdef";
    const PATIENCE: Duration = Duration::from_secs(180);

    /// A temporary directory, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("spezado-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Scratch(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A program that serves, ended when dropped.
    struct Served {
        program: Child,
        port: u16,
    }

    impl Drop for Served {
        fn drop(&mut self) {
            let _ = self.program.kill();
            let _ = self.program.wait();
        }
    }

    impl Served {
        fn start(program: &str, before: &[&str], folder: &Scratch) -> Self {
            let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
            Served::start_with(program, &[before, &["--port", &port.to_string()]].concat(), port, folder)
        }

        /// The arguments say that it listens at `port`.
        fn start_with(program: &str, arguments: &[&str], port: u16, folder: &Scratch) -> Self {
            let program = Command::new(program)
                .args(arguments)
                .arg("--dir")
                .arg(&folder.0)
                .env("SPEZADO_KEYCHAIN", "0")
                .env("SPEZADO_PAIRING_CODE", CODE)
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let served = Served { program, port };
            let start = Instant::now();
            while TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err() {
                assert!(start.elapsed() < PATIENCE, "it serves");
                std::thread::sleep(Duration::from_millis(50));
            }
            served
        }

        fn post(&self, path: &str, token: &str, media_type: &str, body: &[u8]) -> Value {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).unwrap();
            stream.set_read_timeout(Some(PATIENCE)).unwrap();
            let head = format!(
                "POST /api/v1{path} HTTP/1.0\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\n\
             Content-Type: {media_type}\r\nContent-Length: {}\r\n\r\n",
                self.port,
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
            let mut answer = Vec::new();
            stream.read_to_end(&mut answer).unwrap();
            let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            assert_eq!(&answer[9..12], b"200", "{path}: {}", String::from_utf8_lossy(&answer));
            serde_json::from_slice(&answer[end + 4..]).unwrap()
        }
    }

    /// Whether the program `parent` has started one for a file, which is still there.
    fn at_a_file(parent: u32) -> bool {
        let said = Command::new("ps").args(["-A", "-o", "ppid=,args="]).output().unwrap().stdout;
        String::from_utf8_lossy(&said).lines().any(|line| {
            line.contains("--work-apart") && line.split_whitespace().next() == Some(parent.to_string().as_str())
        })
    }

    /// Sets up books, reads a photo through the API of the program, and looks meanwhile where it is read.
    fn reads_apart(program: &str, before: &[&str], name: &str) {
        let folder = Scratch::new(name);
        let served = Served::start(program, before, &folder);
        let paired =
            served.post("/pair", "", "application/json", json!({"code": CODE, "name": "test"}).to_string().as_bytes());
        let token = paired["token"].as_str().unwrap();
        let ada = json!({"name": "Ada", "from": "2026-01-01", "accounting": "de-cash-basis", "vat_scheme": "de-regular",
        "vat_basis": "cash", "vat_period": "quarter", "chart": "de-skr03"});
        let books = served.post("/books", token, "application/json", ada.to_string().as_bytes());
        let path = format!("/books/{}/documents?name=receipt.jpg&payment=cash", books["id"].as_str().unwrap());
        let (read, seen) = std::thread::scope(|scope| {
            let reading = scope.spawn(|| served.post(&path, token, "application/octet-stream", PHOTO));
            let mut seen = false;
            while !reading.is_finished() {
                seen |= at_a_file(served.program.id());
                std::thread::sleep(Duration::from_millis(10));
            }
            (reading.join().unwrap(), seen)
        });
        assert_eq!(read["reading"]["total"]["value"], "12.39", "{read}");
        assert!(seen, "a process of its own read it");
        assert!(!at_a_file(served.program.id()), "and has ended");
    }

    /// Tells the program to stop as a system does, and waits until it has.
    fn stop(mut served: Served) {
        let told = Command::new("kill").args(["-TERM", &served.program.id().to_string()]).status().unwrap();
        assert!(told.success());
        let start = Instant::now();
        let ended = loop {
            if let Some(ended) = served.program.try_wait().unwrap() {
                break ended;
            }
            assert!(start.elapsed() < PATIENCE, "it stops");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(ended.success(), "in order, not by the signal: {ended}");
    }

    #[test]
    fn told_to_stop_as_soon_as_it_serves_it_ends_in_order() {
        let folder = Scratch::new("stop-serve");
        stop(Served::start(SPEZADO, &["serve"], &folder));
        // For people, too: with the settings of a server, whose provider nobody asks here.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        let settings = folder.0.join("server.toml");
        let text = format!(
            "public_url = \"http://127.0.0.1:{port}/\"\nlisten = \"127.0.0.1:{port}\"\n\
             [provider]\nissuer = \"http://127.0.0.1:9\"\nclient_id = \"spezado\"\n\
             client_secret = \"test\"\neveryone = true\nallow_private = true\n"
        );
        std::fs::write(&settings, text).unwrap();
        stop(Served::start_with(SPEZADO, &["serve", "--server", settings.to_str().unwrap()], port, &folder));
    }

    #[test]
    fn the_server_reads_a_receipt_in_a_process_of_its_own() {
        reads_apart(SPEZADO, &["serve"], "apart-serve");
    }

    /// Shows an icon in the menu bar while it runs: `cargo test -p spezado --features tray --test apart -- --ignored`.
    #[cfg(feature = "tray")]
    #[test]
    #[ignore = "shows an icon in the menu bar"]
    fn the_menu_bar_reads_a_receipt_in_a_process_of_its_own() {
        reads_apart(TRAY, &[], "apart-tray");
        reads_apart(SPEZADO, &["tray"], "apart-spezado-tray");
    }
}
