use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// 主密钥（AES-256-GCM）：优先 OS Keychain（Keychain/凭据管理器/Secret Service），
/// Linux 极简环境无 Secret Service 时兜底为 app 数据目录下的密钥文件（chmod 600）。
pub struct MasterKey(pub [u8; 32]);

const SERVICE: &str = "LiteInvoke";
const USER: &str = "master-key";

pub fn load_or_create(app: &AppHandle) -> Result<MasterKey, Box<dyn std::error::Error>> {
    if let Ok(key) = try_keyring() {
        return Ok(key);
    }
    let key = try_file(app)?;
    Ok(key)
}

fn try_keyring() -> Result<MasterKey, ()> {
    let entry = keyring::Entry::new(SERVICE, USER).map_err(|_| ())?;
    match entry.get_password() {
        Ok(b64) => {
            let raw = B64.decode(b64).map_err(|_| ())?;
            if raw.len() != 32 {
                return Err(());
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            Ok(MasterKey(key))
        }
        Err(keyring::Error::NoEntry) => {
            let key = random_key();
            entry
                .set_password(&B64.encode(key.0))
                .map_err(|_| ())?;
            Ok(key)
        }
        Err(_) => Err(()),
    }
}

fn try_file(app: &AppHandle) -> Result<MasterKey, Box<dyn std::error::Error>> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path: PathBuf = dir.join("master.key");
    if path.exists() {
        let raw = std::fs::read(&path)?;
        if raw.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            return Ok(MasterKey(key));
        }
    }
    let key = random_key();
    std::fs::write(&path, key.0)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(key)
}

fn random_key() -> MasterKey {
    let cipher = Aes256Gcm::generate_key(&mut OsRng);
    MasterKey(cipher.into())
}

/// AES-256-GCM 加密：输出 base64(nonce(12) || ciphertext)
pub fn encrypt(key: &MasterKey, plaintext: &str) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(&key.0).map_err(|e| format!("密钥初始化失败：{e}"))?;
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ct = cipher
        .encrypt(&nonce, plaintext.as_bytes())
        .map_err(|e| format!("加密失败：{e}"))?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(B64.encode(out))
}

/// 解密（兼容失败返回 None，由调用方决定降级）
pub fn decrypt(key: &MasterKey, b64: &str) -> Option<String> {
    let raw = B64.decode(b64).ok()?;
    if raw.len() < 13 {
        return None;
    }
    let (nonce, ct) = raw.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(&key.0).ok()?;
    let pt = cipher
        .decrypt(Nonce::from_slice(nonce), ct)
        .ok()?;
    String::from_utf8(pt).ok()
}
