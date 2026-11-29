use std::{env, fs, process::ExitCode};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer as _, SigningKey};

#[allow(dead_code)]
#[path = "../src/update/signature.rs"]
mod signature;

const KEY_VARIABLE: &str = "STERNEGIT_UPDATE_KEY";
const USAGE: &str = "sign_feed <latest.json>   writes <latest.json>.sig\nsign_feed --public        prints the public key the secret key gives";

fn main() -> ExitCode {
    match run() {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, String> {
    let asked = env::args().nth(1).ok_or(USAGE)?;
    let key = secret_key()?;
    let public = key.verifying_key().to_bytes();
    if asked == "--public" {
        return Ok(rust_array(&public));
    }
    if public != signature::RELEASE_KEY {
        return Err(format!(
            "{KEY_VARIABLE} isn't the key SterneGit trusts. Its public key is\n{}\nbut src/update/signature.rs holds another.",
            rust_array(&public)
        ));
    }
    let feed = fs::read(&asked).map_err(|error| format!("Couldn't read {asked}: {error}"))?;
    let signature = STANDARD.encode(key.sign(&feed).to_bytes());
    if !signature::signed_by(&signature::RELEASE_KEY, &feed, signature.as_bytes()) {
        return Err("The signature just made doesn't verify".to_owned());
    }
    let into = format!("{asked}{}", signature::SIGNATURE_SUFFIX);
    fs::write(&into, format!("{signature}\n")).map_err(|error| format!("Couldn't write {into}: {error}"))?;
    Ok(format!("Signed {asked} into {into}"))
}

fn secret_key() -> Result<SigningKey, String> {
    let held = env::var(KEY_VARIABLE).map_err(|_| format!("Set {KEY_VARIABLE} to the base64 secret key"))?;
    let seed: [u8; signature::KEY_BYTES] = STANDARD
        .decode(held.trim())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| format!("{KEY_VARIABLE} isn't {} bytes of base64", signature::KEY_BYTES))?;
    Ok(SigningKey::from_bytes(&seed))
}

fn rust_array(bytes: &[u8]) -> String {
    let listed: Vec<String> = bytes.iter().map(|byte| format!("0x{byte:02x}")).collect();
    format!("[{}]", listed.join(", "))
}
