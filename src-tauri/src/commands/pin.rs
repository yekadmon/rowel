//! Installed Linux copies only. This gate opens a locked session. It never
//! proves a password, satisfies a step-up or answers an extension request.

mod tpm;

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

use super::{blocking, same_session, setup::begin_step, unlocked_epoch};
use crate::crypto::VaultKey;
use crate::error::{Error, Result};
use crate::models::UnlockResult;
use crate::state::AppState;
use crate::{appkey, auth, storage, workspace};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enrolled: bool,
    available: bool,
    can_enroll: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    password_due: Option<u32>,
}

// PIN enrollment always proves the password, so a missing proof, unlike a
// pre-existing biometric enrollment, must send the user to the password too.
fn password_due(app: &AppHandle) -> Option<u32> {
    let days = crate::settings::current(app).password_reentry_days;
    let proved = auth::proved_at(app);
    (proved.is_none() || auth::reentry_due(proved, days, auth::now_ms())).then_some(days)
}

pub(super) fn status(app: &AppHandle, root: &Path, openable: bool) -> Option<Status> {
    if storage::portable_root().is_some() {
        return None;
    }
    let enrolled = root.join(storage::PIN_FILE).is_file();
    let can_enroll = root.join(storage::KDF_SIDECAR_FILE).is_file() && tpm::accessible();
    let available = enrolled && can_enroll && openable;
    Some(Status {
        enrolled,
        available,
        can_enroll,
        password_due: available.then(|| password_due(app)).flatten(),
    })
}

fn installed_root(app: &AppHandle) -> Result<PathBuf> {
    if storage::portable_root().is_some() {
        return Err(Error::PinUnavailable);
    }
    storage::root_dir(app)
}

fn require_primary(root: &Path) -> Result<()> {
    if !root
        .join(storage::DB_FILE)
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        return Err(Error::PinStale);
    }
    Ok(())
}

fn validate(pin: &str) -> Result<()> {
    if !(6..=12).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::PinInvalid);
    }
    Ok(())
}

// A new KDF descriptor retires the enrollment even if a crash or an older
// client left the old file in place. Check the public copy before a TPM try,
// then the sealed copy before using the key. No PIN-derived bytes on disk.
const FORMAT: &[u8] = b"Rowel-PIN\x01";

fn binding(root: &Path) -> Result<[u8; 32]> {
    let kdf = storage::read_regular_file_capped(&root.join(storage::KDF_SIDECAR_FILE), 16384)
        .map_err(|_| Error::PinStale)?;
    Ok(Sha256::digest(kdf).into())
}

fn enroll(
    root: &Path,
    material: &[u8],
    seal: impl FnOnce(&[u8]) -> Result<Vec<u8>>,
) -> Result<tempfile::NamedTempFile> {
    if material.len() != 32 {
        return Err(Error::PinUnavailable);
    }
    let tag = binding(root)?;
    let mut data = Zeroizing::new(Vec::with_capacity(64));
    data.extend_from_slice(&tag);
    data.extend_from_slice(material);
    let sealed = seal(&data)?;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(FORMAT)?;
    file.write_all(&tag)?;
    file.write_all(&sealed)?;
    file.as_file().sync_all()?;
    Ok(file)
}

fn retrieve(
    root: &Path,
    unseal: impl FnOnce(&[u8]) -> Result<Zeroizing<Vec<u8>>>,
) -> Result<Zeroizing<Vec<u8>>> {
    let file = storage::read_regular_file_capped(&root.join(storage::PIN_FILE), 4096)
        .map_err(|_| Error::PinStale)?;
    let tag = binding(root)?;
    let blob = file
        .strip_prefix(FORMAT)
        .and_then(|b| b.strip_prefix(&tag))
        .filter(|b| b.len() > 32)
        .ok_or(Error::PinStale)?;
    let data = unseal(blob)?;
    let key = data
        .strip_prefix(&tag)
        .filter(|k| k.len() == 32)
        .ok_or(Error::PinStale)?;
    Ok(Zeroizing::new(key.to_vec()))
}

// Stage the slow work outside the session guard. Only the final rename or
// unlink takes it: a lock winning that race leaves the old enrollment intact.
fn publish(
    root: &Path,
    state: &AppState,
    epoch: crate::session::Epoch,
    staged: Option<tempfile::NamedTempFile>,
) -> Result<()> {
    let path = root.join(storage::PIN_FILE);
    {
        let session = state.session.lock();
        session.store_at(epoch)?;
        if let Some(file) = staged {
            file.persist(path).map_err(|e| e.error)?;
        } else {
            storage::remove_if_present(&path)?;
        }
    }
    // The change is already visible. As in core::atomic, a filesystem
    // without directory sync must not report a failed change to the caller.
    if let Ok(dir) = std::fs::File::open(root) {
        let _ = dir.sync_all();
    }
    Ok(())
}

#[tauri::command]
pub async fn set_pin(
    password: Zeroizing<String>,
    pin: Zeroizing<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<()> {
    validate(&pin)?;
    let _step = begin_step(&state)?;
    let epoch = unlocked_epoch(&state)?;
    let root = installed_root(&app)?;
    require_primary(&root)?;
    let material =
        super::vault_password::verify_master_password(&app, &root, &state, password).await?;
    same_session(&state, epoch)?;
    blocking(move || {
        let staged = enroll(&root, &material, |data| {
            tpm::seal(tpm::device()?, &pin, data)
        })?;
        publish(&root, &app.state::<AppState>(), epoch, Some(staged))
    })
    .await
}

#[tauri::command]
pub async fn disable_pin(
    password: Zeroizing<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<()> {
    let _step = begin_step(&state)?;
    let epoch = unlocked_epoch(&state)?;
    let root = installed_root(&app)?;
    require_primary(&root)?;
    super::vault_password::verify_master_password(&app, &root, &state, password).await?;
    blocking(move || publish(&root, &app.state::<AppState>(), epoch, None)).await
}

fn stale_key(e: Error) -> Error {
    match e {
        Error::InvalidPassword => Error::PinStale,
        other => other,
    }
}

#[tauri::command]
pub async fn unlock_pin(
    pin: Zeroizing<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UnlockResult> {
    validate(&pin)?;
    let _step = begin_step(&state)?;
    let ticket = {
        let session = state.session.lock();
        if session.is_live() {
            return Err(Error::StaleSession);
        }
        session.ticket()
    };
    let root = installed_root(&app)?;
    auth::recover_interrupted_rekey_in(&root)?;
    auth::recover_interrupted_rekey(&app, &state)?;
    require_primary(&root)?;
    if let Some(days) = password_due(&app) {
        return Err(Error::PasswordReentryDue { days });
    }
    let active = workspace::active_id(&app);
    let primary = active == workspace::PRIMARY_ID;
    if !storage::db_exists(&app) || (!primary && !appkey::is_wrapped(&root, &active)) {
        return Err(Error::PinStale);
    }
    let app_key = blocking(move || {
        let material = retrieve(&root, |blob| tpm::unseal(tpm::device()?, &pin, blob))?;
        let key = VaultKey::from_material(material, true);
        // A secondary's wrapped key is not proof that the primary still
        // opens. Never pass a stale key to unwrap_key: it can retire files.
        if !primary {
            auth::open_closed(&root, &key).map_err(stale_key)?;
        }
        Ok(key)
    })
    .await?;
    let material = Zeroizing::new(app_key.biometric_material().to_vec());
    let key = if primary {
        app_key
    } else {
        appkey::unwrap_key(&app, &active, &material).ok_or(Error::PinStale)?
    };
    let (key, store, entries) = super::auth::open_off_thread(&app, key)
        .await
        .map_err(stale_key)?;
    let sync_configured = storage::sync_configured(&app);
    let opened = crate::session::open(&app, ticket, key, store, sync_configured)
        .ok_or_else(crate::session::locked_meanwhile)?;
    super::auth::seed_vault_name(&app, &state);
    appkey::open_all(&app, &material);
    Ok(UnlockResult {
        entries,
        sync_configured,
        session: opened.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SqliteStore;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_ascii_digits_within_the_bounds_reach_the_device() {
        for s in [
            "",
            "12345",
            "1234567890123",
            " 123456",
            "123456\n",
            "１２３４５６",
        ] {
            assert!(validate(s).is_err());
        }
        assert!(validate("001234").is_ok());
        assert!(validate("123456789012").is_ok());
    }

    fn open(dir: &Path, state: &AppState) -> crate::session::Epoch {
        let key = VaultKey::Argon2 {
            master: Zeroizing::new(vec![42; 32]),
        };
        let store = SqliteStore::open(&dir.join(storage::DB_FILE), &*key.sqlcipher_key()).unwrap();
        let mut session = state.session.lock();
        session.set(key, store, false);
        session.epoch()
    }

    #[test]
    fn a_lock_during_change_or_disable_preserves_the_old_enrollment() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(storage::PIN_FILE);
        fs::write(root.join(storage::KDF_SIDECAR_FILE), "original").unwrap();
        let state = AppState::default();
        let epoch = open(root, &state);
        let stage = |value| enroll(root, &[42; 32], |_| Ok(vec![value; 64])).unwrap();
        publish(root, &state, epoch, Some(stage(1))).unwrap();
        let old = fs::read(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let next = stage(2);
        state.session.lock().clear_for_test();
        let current = open(root, &state);
        assert!(publish(root, &state, epoch, Some(next)).is_err());
        assert!(publish(root, &state, epoch, None).is_err());
        assert_eq!(fs::read(&path).unwrap(), old);
        publish(root, &state, current, None).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn an_old_or_damaged_file_is_refused_before_spending_a_try() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(storage::PIN_FILE);
        let kdf = root.join(storage::KDF_SIDECAR_FILE);
        fs::write(&kdf, "original").unwrap();
        let file = enroll(root, &[42; 32], |_| Ok(vec![1; 64])).unwrap();
        file.persist(&path).unwrap();
        let refuse = || {
            assert!(matches!(
                retrieve(root, |_| panic!("called TPM")),
                Err(Error::PinStale)
            ))
        };
        fs::write(&kdf, "changed").unwrap();
        refuse();
        fs::write(&kdf, "original").unwrap();
        // A plausible header does not excuse a different binding in the seal.
        assert!(matches!(
            retrieve(root, |_| Ok(Zeroizing::new(vec![0; 64]))),
            Err(Error::PinStale)
        ));
        fs::write(&path, FORMAT).unwrap();
        refuse();
        fs::write(&path, [0; 4097]).unwrap();
        refuse();
    }

    // This test can spend an attempt. Only ever connect to a newly started
    // loopback simulator. No environment overrides, device TCTI or fallback.
    #[test]
    #[ignore = "requires swtpm and the swtpm TCTI"]
    fn swtpm_enroll_reopen_change_and_count_a_wrong_pin() {
        use std::process::{Child, Command};
        use tss_esapi::{
            constants::PropertyTag, handles::AuthHandle, structures::Auth, Context, TctiNameConf,
        };

        struct Emulator(Child);
        impl Drop for Emulator {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let pid = root.join("simulator.pid");
        let mut emulator = Emulator(
            Command::new("swtpm")
                .args(["socket", "--tpm2", "--pid"])
                .arg(format!("file={}", pid.display()))
                .arg("--tpmstate")
                .arg(format!("dir={}", root.display()))
                .args([
                    "--server",
                    "type=tcp,bindaddr=127.0.0.1,port=2321",
                    "--ctrl",
                    "type=tcp,bindaddr=127.0.0.1,port=2322",
                    "--flags",
                    "not-need-init,startup-clear",
                ])
                .spawn()
                .unwrap(),
        );
        let connect = || {
            Context::new(TctiNameConf::Swtpm(
                "host=127.0.0.1,port=2321".parse().unwrap(),
            ))
            .unwrap()
        };
        let expected = emulator.0.id().to_string();
        let ready = (0..100).any(|_| {
            assert!(emulator.0.try_wait().unwrap().is_none());
            if fs::read_to_string(&pid).is_ok_and(|s| s.trim() == expected) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            false
        });
        assert!(ready, "swtpm did not publish its PID");
        assert!(emulator.0.try_wait().unwrap().is_none());
        // A fresh simulator starts with no lockout authorization. Only this
        // disposable instance is provisioned, and only by the test.
        assert!(matches!(
            tpm::seal(connect(), "001234", &[0; 64]),
            Err(Error::PinUnavailable)
        ));
        connect()
            .execute_with_nullauth_session(|ctx| {
                ctx.hierarchy_change_auth(AuthHandle::Lockout, Auth::try_from(vec![7; 32])?)
            })
            .unwrap();
        fs::write(root.join(storage::KDF_SIDECAR_FILE), "test descriptor").unwrap();
        let state = AppState::default();
        let epoch = open(root, &state);
        let set = |pin| {
            let staged = enroll(root, &[42; 32], |d| tpm::seal(connect(), pin, d)).unwrap();
            publish(root, &state, epoch, Some(staged)).unwrap();
        };
        let get = |pin| retrieve(root, |b| tpm::unseal(connect(), pin, b));
        set("001234");
        assert_eq!(&*get("001234").unwrap(), &[42; 32]);
        set("567890");
        assert_eq!(&*get("567890").unwrap(), &[42; 32]);
        let count = || {
            connect()
                .get_tpm_property(PropertyTag::LockoutCounter)
                .unwrap()
                .unwrap()
        };
        let before = count();
        assert!(matches!(get("001234"), Err(Error::PinInvalid)));
        assert_eq!(count(), before + 1);
        publish(root, &state, epoch, None).unwrap();
        assert!(matches!(get("567890"), Err(Error::PinStale)));
    }
}
