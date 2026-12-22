//! 登录密码加密，对应 new-api `common/password_crypto.go` 的 v2 格式：
//! `v2.<RSA-OAEP-SHA256(label="password-v2") 包装的 AES-256 密钥>.<12 字节 nonce>.<AES-GCM 密文(AAD="password-v2:<kid>")>`，
//! 三段都是标准 base64。

use aes_gcm::aead::{Aead, Generate, Key, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rsa::pkcs8::DecodePublicKey;
use rsa::{Oaep, PublicKey};
use sha2::Sha256;

use crate::error::{AppError, AppResult};

pub fn encrypt_password_v2(password: &str, public_key_pem: &str, kid: &str) -> AppResult<String> {
    let fail = |_| AppError::Internal("登录密码加密失败".into());
    let public_key = PublicKey::from_public_key_pem(public_key_pem).map_err(|_| fail(()))?;

    let key = Key::<Aes256Gcm>::generate();
    let nonce = Nonce::generate();
    let cipher = Aes256Gcm::new(&key);
    let aad = format!("password-v2:{kid}");
    let ciphertext = cipher
        .encrypt(&nonce, Payload { msg: password.as_bytes(), aad: aad.as_bytes() })
        .map_err(|_| fail(()))?;

    let padding = Oaep::<Sha256>::new_with_label(b"password-v2".as_slice());
    let wrapped = public_key
        .encrypt(&mut rand::rng(), padding, key.as_slice())
        .map_err(|_| fail(()))?;

    Ok(format!(
        "v2.{}.{}.{}",
        STANDARD.encode(wrapped),
        STANDARD.encode(nonce.as_slice()),
        STANDARD.encode(ciphertext)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::PrivateKey;
    use rsa::pkcs8::{EncodePublicKey, LineEnding};

    /// 按服务端的解密步骤还原，确认格式一致
    #[test]
    fn roundtrip_matches_server_format() {
        let private = PrivateKey::new(&mut rand::rng(), 2048).unwrap();
        let pem = private.to_public_key().to_public_key_pem(LineEnding::LF).unwrap();
        let out = encrypt_password_v2("密码abc123", &pem, "kid1").unwrap();

        let parts: Vec<&str> = out.split('.').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], "v2");
        let wrapped = STANDARD.decode(parts[1]).unwrap();
        let nonce = STANDARD.decode(parts[2]).unwrap();
        let ct = STANDARD.decode(parts[3]).unwrap();
        assert_eq!(nonce.len(), 12);

        let key = private.decrypt(Oaep::<Sha256>::new_with_label(b"password-v2".as_slice()), &wrapped).unwrap();
        assert_eq!(key.len(), 32);
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let plain = cipher
            .decrypt(
                &Nonce::try_from(nonce.as_slice()).unwrap(),
                Payload { msg: &ct, aad: b"password-v2:kid1" },
            )
            .unwrap();
        assert_eq!(String::from_utf8(plain).unwrap(), "密码abc123");
    }
}
