// A window around the local server, nothing more.
//
// The studio is a client of the engine and the engine is headless. This shell starts the same
// Bun server `kin studio` starts, waits for it to answer, then shows it. It holds no document
// and no logic of its own, so closing the window loses nothing but the window.

use std::io::Read;
use std::net::TcpStream;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn arg(flag: &str, fallback: &str) -> String {
    let argv: Vec<String> = std::env::args().collect();
    match argv.iter().position(|a| a == flag) {
        Some(i) => argv.get(i + 1).cloned().unwrap_or_else(|| fallback.to_string()),
        None => fallback.to_string(),
    }
}

/// The port file the server writes once it has bound, so a busy port cannot make the window
/// show a different studio than the one it started.
fn port_file() -> String {
    let project = arg("--project", ".");
    std::path::Path::new(&project)
        .join(".kinema")
        .join("cache")
        .join("studio-port")
        .display()
        .to_string()
}

/// Where the server writes its request log, so what the webview asked for can be read back
/// without inspecting a native surface.
fn log_file() -> String {
    let project = arg("--project", ".");
    std::path::Path::new(&project)
        .join(".kinema")
        .join("cache")
        .join("studio-requests.log")
        .display()
        .to_string()
}

fn spawn_server(port: &str) -> Option<Child> {
    let server = std::env::var("KIN_STUDIO_SERVER").unwrap_or_else(|_| {
        let mut dir = std::env::current_dir().unwrap_or_default();
        dir.push("server.ts");
        dir.display().to_string()
    });
    let kin = arg("--kin", "kin");
    Command::new(std::env::var("BUN").unwrap_or_else(|_| "bun".to_string()))
        .arg(&server)
        .arg("--project")
        .arg(arg("--project", "."))
        .arg("--port")
        .arg(port)
        .arg("--kin")
        .arg(kin)
        .arg("--port-file")
        .arg(port_file())
        .arg("--log")
        .arg(log_file())
        .spawn()
        .ok()
}

/// Wait for the server to write the port it bound, then for that port to answer, so the
/// window never opens on a refusal page or on someone else's studio.
fn wait_for(port: &str) -> Option<String> {
    let file = std::path::PathBuf::from(port_file());
    let deadline = Instant::now() + Duration::from_secs(25);
    let mut bound = port.to_string();
    while Instant::now() < deadline {
        if let Ok(text) = std::fs::read_to_string(&file) {
            let trimmed = text.trim().to_string();
            if !trimmed.is_empty() {
                bound = trimmed;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let addr = format!("127.0.0.1:{bound}");
    while Instant::now() < deadline {
        if let Ok(mut stream) = TcpStream::connect(&addr) {
            let mut buf = [0u8; 1];
            let _ = stream.read(&mut buf);
            return Some(bound);
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    None
}

fn main() {
    let port = arg("--port", "7331");
    let _ = std::fs::remove_file(port_file());
    let mut child = spawn_server(&port);
    let bound = match wait_for(&port) {
        Some(bound) => bound,
        None => {
            eprintln!("the studio server did not answer on 127.0.0.1:{port}");
            port
        }
    };
    let url = format!("http://127.0.0.1:{bound}/");
    tauri::Builder::default()
        .setup(move |app| {
            let parsed = url.parse().expect("a loopback url");
            tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::External(parsed))
                .title("kin studio")
                .inner_size(1500.0, 940.0)
                .min_inner_size(1100.0, 700.0)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the studio window");
    if let Some(child) = child.as_mut() {
        let _ = child.kill();
    }
}
