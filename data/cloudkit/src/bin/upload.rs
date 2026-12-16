//! Public data files into CloudKit's public database, as DataFile records,
//! only those new or changed since the last upload (a manifest of hashes
//! beside this crate: uploaded-<environment>.json).
//!
//!     cloudkit-upload [--environment production] --source fred FILE ...
//!     cloudkit-upload --source hud --period 2026 data/hud/cache/fmr/2026.zip
//!
//! The environment is development by default; the TestFlight and App Store
//! builds read production.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

fn main() -> Result<(), Box<dyn Error>> {
    let (mut environment, mut source, mut period, mut files) = ("development".to_string(), None, String::new(), Vec::new());
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--environment" => environment = args.next().ok_or("--environment needs a name")?,
            "--source" => source = Some(args.next().ok_or("--source needs a name")?),
            "--period" => period = args.next().ok_or("--period needs a value")?,
            _ => files.push(PathBuf::from(a)),
        }
    }
    let source = source.ok_or("usage: cloudkit-upload [--environment E] --source S [--period P] FILE ...")?;
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("uploaded-{}.json", environment));
    let mut manifest: BTreeMap<String, String> = std::fs::read(&manifest_path).ok()
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let client = cloudkit::Client::from_keybase(&environment)?;
    let (mut sent, mut kept, mut failed) = (0, 0, 0);
    for file in &files {
        let name = file.file_name().ok_or("a file without a name")?.to_string_lossy().to_string();
        let bytes = std::fs::read(file)?;
        let sha = Sha256::digest(&bytes).iter().map(|b| format!("{:02x}", b)).collect::<String>();
        let key = format!("{}/{}", source, name);
        if manifest.get(&key) == Some(&sha) { kept += 1; continue }
        // Once more after a pause: the network after wake, a refused burst.
        let put = client.put_file(&source, &name, &period, &bytes)
            .or_else(|_| { std::thread::sleep(std::time::Duration::from_secs(30)); client.put_file(&source, &name, &period, &bytes) });
        match put {
            Ok(()) => {
                manifest.insert(key, sha);
                sent += 1;
                std::fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;
            }
            Err(e) => { failed += 1; eprintln!("{}: {}", name, e) }
        }
    }
    eprintln!("{} {}: {} sent, {} unchanged, {} failed", environment, source, sent, kept, failed);
    if failed > 0 { std::process::exit(1) }
    Ok(())
}
