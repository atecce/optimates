//! CloudKit Web Services with a server-to-server key: the Mac writing
//! public data into the container's public database, where every device
//! reads it (the read layers: the device, then the owner's clouds, then
//! the sources). Files go up as assets on DataFile records
//! (CloudKit/schema.ckdb), one per file: the record's name is the source
//! and the file's ("fred/DCOILBRENTEU.csv").
//!
//! A request is signed with the key: ECDSA P-256 over "date:base64(SHA-256
//! of the body):subpath", the key's id and the date in headers
//! (developer.apple.com, CloudKit Web Services, "Composing Web Service
//! Requests"). The key and its id are read from Keybase
//! (etc/cloudkit/: server-to-server.pem and key-id for development,
//! server-to-server-production.pem and key-id-production for production),
//! never printed.

use std::error::Error;
use std::process::Command;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const CONTAINER: &str = "iCloud.pub.atec.optimates";
const API: &str = "https://api.apple-cloudkit.com";

pub struct Client {
    key_id: String,
    key: SigningKey,
    /// "development" or "production".
    environment: String,
    http: reqwest::blocking::Client,
}

fn keybase(path: &str) -> Result<String, Box<dyn Error>> {
    let keybase = std::env::var("KEYBASE").unwrap_or_else(|_| "/usr/local/bin/keybase".into());
    let out = Command::new(keybase).args(["fs", "read", path]).output()?;
    if !out.status.success() {
        return Err(format!("keybase fs read {}: failed", path).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

impl Client {
    /// With the key in Keybase, for an environment.
    pub fn from_keybase(environment: &str) -> Result<Client, Box<dyn Error>> {
        // A key pair per environment: production's in files named for it,
        // development's (the first) in the plain ones.
        let (id_file, pem_file) = if environment == "development" {
            ("key-id".to_string(), "server-to-server.pem".to_string())
        } else {
            (format!("key-id-{}", environment), format!("server-to-server-{}.pem", environment))
        };
        let key_id = keybase(&format!("/keybase/private/atec/etc/cloudkit/{}", id_file))?.trim().to_string();
        let pem = keybase(&format!("/keybase/private/atec/etc/cloudkit/{}", pem_file))?;
        // openssl ecparam -genkey writes SEC1 ("EC PRIVATE KEY"); PKCS#8 too.
        let key = p256::SecretKey::from_sec1_pem(&pem).map(SigningKey::from)
            .or_else(|_| SigningKey::from_pkcs8_pem(&pem))
            .map_err(|_| "the server-to-server key in Keybase isn't a P-256 private key")?;
        Ok(Client { key_id, key, environment: environment.into(), http: reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(600)).build()? })
    }

    fn subpath(&self, operation: &str) -> String {
        format!("/database/1/{}/{}/public/{}", CONTAINER, self.environment, operation)
    }

    /// A signed POST of a JSON body to an operation ("records/modify").
    fn post(&self, operation: &str, body: &Value) -> Result<Value, Box<dyn Error>> {
        let body = serde_json::to_vec(body)?;
        let subpath = self.subpath(operation);
        let date = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let message = format!("{}:{}:{}", date, B64.encode(Sha256::digest(&body)), subpath);
        let signature: Signature = self.key.sign(message.as_bytes());
        let res = self.http.post(format!("{}{}", API, subpath))
            .header("Content-Type", "application/json")
            .header("X-Apple-CloudKit-Request-KeyID", &self.key_id)
            .header("X-Apple-CloudKit-Request-ISO8601Date", &date)
            .header("X-Apple-CloudKit-Request-SignatureV1", B64.encode(signature.to_der().as_bytes()))
            .body(body).send()?;
        let status = res.status();
        let reply: Value = res.json().unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(format!("{} {}: {}", operation, status, reply).into());
        }
        Ok(reply)
    }

    /// One file as a DataFile record: its bytes uploaded as the record's
    /// asset, then the record saved (replacing one of the same name).
    pub fn put_file(&self, source: &str, name: &str, period: &str, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
        let record_name = format!("{}/{}", source, name);
        let tokens = self.post("assets/upload", &json!({
            "tokens": [{ "recordType": "DataFile", "fieldName": "file", "recordName": record_name }]
        }))?;
        let url = tokens["tokens"][0]["url"].as_str().ok_or("assets/upload: no URL")?;
        let uploaded: Value = self.http.post(url).header("Content-Type", "application/octet-stream").body(bytes.to_vec()).send()?.error_for_status()?.json()?;
        let receipt = uploaded.get("singleFile").cloned().ok_or("the asset upload returned no file")?;
        let sha = Sha256::digest(bytes).iter().map(|b| format!("{:02x}", b)).collect::<String>();
        let reply = self.post("records/modify", &json!({
            "operations": [{
                "operationType": "forceReplace",
                "record": {
                    "recordName": record_name, "recordType": "DataFile",
                    "fields": {
                        "source": { "value": source }, "name": { "value": name }, "period": { "value": period },
                        "bytes": { "value": bytes.len() }, "sha256": { "value": sha }, "file": { "value": receipt },
                    }
                }
            }]
        }))?;
        if let Some(err) = reply["records"][0].get("serverErrorCode") {
            return Err(format!("{}: {} {}", record_name, err, reply["records"][0]["reason"]).into());
        }
        Ok(())
    }

    /// An alert for the owner's devices: an Alert record, which the apps'
    /// subscription turns into a push notification (on the phone, and the
    /// watch beside it) when it's created. `name` keeps it from being sent
    /// twice: one already there is left alone (Ok(false)).
    pub fn alert(&self, name: &str, kind: &str, title: &str, body: &str, url: &str) -> Result<bool, Box<dyn Error>> {
        let now = chrono::Utc::now().timestamp();
        let reply = self.post("records/modify", &json!({
            "operations": [{
                "operationType": "create",
                "record": {
                    "recordName": name, "recordType": "Alert",
                    "fields": {
                        "kind": { "value": kind }, "title": { "value": title }, "body": { "value": body },
                        "url": { "value": url }, "sentAt": { "value": now },
                    }
                }
            }]
        }))?;
        match reply["records"][0].get("serverErrorCode").and_then(|e| e.as_str()) {
            None => Ok(true),
            Some("CONFLICT") => Ok(false),
            Some(err) => Err(format!("{}: {} {}", name, err, reply["records"][0]["reason"]).into()),
        }
    }
}
