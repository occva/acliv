use std::env;
use std::fs;
use std::io::Cursor;
use std::process::ExitCode;

use base64::Engine as _;
use minisign::{KeyAlgorithm, SecretKey, SecretKeyBox, sign};

fn usage() -> ! {
    eprintln!(
        "Usage: acliv-release-tool sign <input-file> <output-signature-file>\n\
         Required env: ACLIV_SIGNING_PRIVATE_KEY (base64 minisign secret key), optional ACLIV_SIGNING_PRIVATE_KEY_PASSWORD"
    );
    std::process::exit(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() != 4 || args[1] != "sign" {
        usage();
    }
    let input = &args[2];
    let output = &args[3];
    match sign_file(input, output) {
        Ok(()) => {
            eprintln!("Signed {input} -> {output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("acliv-release-tool: {error}");
            ExitCode::FAILURE
        }
    }
}

fn sign_file(input: &str, output: &str) -> Result<(), String> {
    let private_key = env::var("ACLIV_SIGNING_PRIVATE_KEY")
        .map_err(|_| "ACLIV_SIGNING_PRIVATE_KEY is not set".to_string())?;
    let password = env::var("ACLIV_SIGNING_PRIVATE_KEY_PASSWORD").unwrap_or_default();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(private_key.trim())
        .map_err(|e| format!("invalid base64 private key: {e}"))?;
    let key_box_text = String::from_utf8(decoded)
        .map_err(|e| format!("private key is not UTF-8: {e}"))?;
    let secret_key = load_secret_key(&key_box_text, &password)?;
    let bytes = fs::read(input).map_err(|e| format!("read {input}: {e}"))?;
    let signature_box = sign(None, &secret_key, Cursor::new(&bytes), None, None)
        .map_err(|e| format!("signing failed: {e}"))?;
    let signature_text = signature_box.into_string();
    let encoded = base64::engine::general_purpose::STANDARD.encode(signature_text.as_bytes());
    fs::write(output, format!("{encoded}\n")).map_err(|e| format!("write {output}: {e}"))?;
    Ok(())
}

fn load_secret_key(key_box_text: &str, password: &str) -> Result<SecretKey, String> {
    let boxed = SecretKeyBox::from_string(key_box_text)
        .map_err(|e| format!("invalid minisign secret key: {e}"))?;
    match boxed.into_secret_key(Some(password.to_string())) {
        Ok(secret_key) => Ok(secret_key),
        Err(encrypted_error) => SecretKeyBox::from_string(key_box_text)
            .map_err(|e| format!("invalid minisign secret key: {e}"))?
            .into_unencrypted_secret_key()
            .map_err(|_| format!("cannot decrypt minisign secret key: {encrypted_error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minisign_verify::{PublicKey, Signature};

    #[test]
    fn signs_output_that_app_verifier_accepts() {
        let keys = [
            ("encrypted", "some-password"),
            ("encrypted with empty password", ""),
            ("unencrypted", ""),
        ];
        for (label, password) in keys {
            let key = if label == "unencrypted" {
                minisign::KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap()
            } else {
                minisign::KeyPair::generate_encrypted_keypair(
                    KeyAlgorithm::Ed25519,
                    Some(password.to_string()),
                )
                .unwrap()
            };
            let sk_box = key.sk.to_box(None).unwrap().to_string();
            let pk_box = key.pk.to_box().unwrap().to_string();
            env::set_var(
                "ACLIV_SIGNING_PRIVATE_KEY",
                base64::engine::general_purpose::STANDARD.encode(sk_box.as_bytes()),
            );
            if password.is_empty() {
                env::remove_var("ACLIV_SIGNING_PRIVATE_KEY_PASSWORD");
            } else {
                env::set_var("ACLIV_SIGNING_PRIVATE_KEY_PASSWORD", password);
            }

            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("payload.tar.gz");
            let output = dir.path().join("payload.tar.gz.sig");
            let payload = b"acliv updater payload";
            fs::write(&input, payload).unwrap();
            sign_file(input.to_str().unwrap(), output.to_str().unwrap())
                .unwrap_or_else(|error| panic!("{label}: {error}"));

            let sig_b64 = fs::read_to_string(&output).unwrap();
            let sig_text = String::from_utf8(
                base64::engine::general_purpose::STANDARD
                    .decode(sig_b64.trim())
                    .unwrap(),
            )
            .unwrap();
            let signature = Signature::decode(&sig_text).unwrap();
            let public_key = PublicKey::decode(&pk_box).unwrap();
            public_key
                .verify(payload, &signature, true)
                .unwrap_or_else(|error| panic!("{label}: {error}"));
        }

        env::remove_var("ACLIV_SIGNING_PRIVATE_KEY");
        env::remove_var("ACLIV_SIGNING_PRIVATE_KEY_PASSWORD");
    }
}
