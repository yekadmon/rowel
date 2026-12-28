//! A TPM2 sealed-data object. The TPM checks the PIN as the object's
//! authorization, including dictionary-attack accounting. There is no
//! software verifier and no fallback transport.

use tss_esapi::{
    attributes::{ObjectAttributesBuilder, SessionAttributesBuilder},
    constants::{
        tss::{TPMA_PERMANENT_LOCKOUTAUTHSET, TPMA_PERMANENT_OWNERAUTHSET},
        PropertyTag, SessionType, Tss2ResponseCodeKind,
    },
    handles::KeyHandle,
    interface_types::{
        algorithm::HashingAlgorithm, key_bits::RsaKeyBits, resource_handles::Hierarchy,
        session_handles::AuthSession,
    },
    structures::{
        Auth, Digest, KeyedHashScheme, Private, Public, PublicKeyedHashParameters, RsaExponent,
        SensitiveData, SymmetricDefinition, SymmetricDefinitionObject,
    },
    tcti_ldr::TctiNameConf,
    utils, Context,
};
use zeroize::Zeroizing;

use crate::error::{Error, Result};

const DEVICE: &str = "/dev/tpmrm0";

// The launch probe never submits a command or prompts for privileges.
pub(super) fn accessible() -> bool {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(DEVICE)
        .is_ok()
}

pub(super) fn device() -> Result<Context> {
    Context::new(TctiNameConf::Device(DEVICE.parse().map_err(refusal)?)).map_err(refusal)
}

fn refusal(error: tss_esapi::Error) -> Error {
    if let tss_esapi::Error::Tss2Error(code) = error {
        match code.kind() {
            Some(Tss2ResponseCodeKind::Lockout) => return Error::PinBlocked,
            Some(Tss2ResponseCodeKind::Integrity) => return Error::PinStale,
            Some(Tss2ResponseCodeKind::AuthFail) => return Error::PinInvalid,
            _ => {}
        }
    }
    Error::PinUnavailable
}

// Never change the machine's DA policy. Decline an effectively unrestricted
// one and leave at least the last try for other users of this TPM. Another
// process could still race that last check.
fn check_policy(limit: u32, interval: u32, failures: u32) -> Result<()> {
    if !(2..=64).contains(&limit) || interval < 600 {
        return Err(Error::PinUnavailable);
    }
    if failures >= limit - 1 {
        return Err(Error::PinBlocked);
    }
    Ok(())
}

fn property(ctx: &mut Context, tag: PropertyTag) -> Result<u32> {
    ctx.get_tpm_property(tag)
        .map_err(refusal)?
        .ok_or(Error::PinUnavailable)
}

// A fresh context per operation (the library caches properties). Dropping it
// flushes both transient objects and the HMAC session on every exit.
fn parent(ctx: &mut Context) -> Result<KeyHandle> {
    // An unprovisioned lockout hierarchy can reset the counter with the
    // default empty authorization. Never attempt a hierarchy password.
    let flags = property(ctx, PropertyTag::Permanent)?;
    if flags & TPMA_PERMANENT_LOCKOUTAUTHSET == 0 || flags & TPMA_PERMANENT_OWNERAUTHSET != 0 {
        return Err(Error::PinUnavailable);
    }
    let template = utils::create_restricted_decryption_rsa_public(
        SymmetricDefinitionObject::AES_128_CFB,
        RsaKeyBits::Rsa2048,
        RsaExponent::default(),
    )
    .map_err(refusal)?;
    // Only the empty owner and parent authorizations use a password session.
    let key = ctx
        .execute_with_session(Some(AuthSession::Password), |ctx| {
            ctx.create_primary(Hierarchy::Owner, template, None, None, None, None)
        })
        .map_err(refusal)?;
    Ok(key.key_handle)
}

fn protected_session(ctx: &mut Context, parent: KeyHandle, creating: bool) -> Result<()> {
    // A salt encrypted to the storage parent keeps a captured HMAC from
    // becoming a PIN verifier. Encrypt Create's sensitive input or Unseal's
    // sensitive response, respectively.
    let session = ctx
        .start_auth_session(
            Some(parent),
            None,
            None,
            SessionType::Hmac,
            SymmetricDefinition::AES_128_CFB,
            HashingAlgorithm::Sha256,
        )
        .map_err(refusal)?
        .ok_or(Error::PinUnavailable)?;
    let (attributes, mask) = SessionAttributesBuilder::new()
        .with_decrypt(creating)
        .with_encrypt(!creating)
        .build();
    ctx.tr_sess_set_attributes(session, attributes, mask)
        .map_err(refusal)?;
    check_policy(
        property(ctx, PropertyTag::MaxAuthFail)?,
        property(ctx, PropertyTag::LockoutInterval)?,
        property(ctx, PropertyTag::LockoutCounter)?,
    )?;
    ctx.set_sessions((Some(session), None, None));
    Ok(())
}

// Only the unique digest comes from disk. Reconstruct the template so the
// file cannot opt out of DA protection or select a different authorization.
fn sealed_object(unique: Digest) -> Result<Public> {
    let object_attributes = ObjectAttributesBuilder::new()
        .with_fixed_tpm(true)
        .with_fixed_parent(true)
        .with_user_with_auth(true)
        .with_admin_with_policy(true)
        .with_no_da(false)
        .build()
        .map_err(refusal)?;
    Ok(Public::KeyedHash {
        object_attributes,
        name_hashing_algorithm: HashingAlgorithm::Sha256,
        auth_policy: Digest::default(),
        parameters: PublicKeyedHashParameters::new(KeyedHashScheme::Null),
        unique,
    })
}

pub(super) fn seal(mut ctx: Context, pin: &str, data: &[u8]) -> Result<Vec<u8>> {
    let parent = parent(&mut ctx)?;
    protected_session(&mut ctx, parent, true)?;
    let object = ctx
        .create(
            parent,
            sealed_object(Digest::default())?,
            Some(Auth::try_from(pin.as_bytes()).map_err(refusal)?),
            Some(SensitiveData::try_from(data).map_err(refusal)?),
            None,
            None,
        )
        .map_err(refusal)?;
    let Public::KeyedHash { unique, .. } = object.out_public else {
        return Err(Error::PinUnavailable);
    };
    if unique.len() != 32 {
        return Err(Error::PinUnavailable);
    }
    Ok([unique.value(), object.out_private.value()].concat())
}

pub(super) fn unseal(mut ctx: Context, pin: &str, blob: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (digest, private) = blob.split_at_checked(32).ok_or(Error::PinStale)?;
    let public = sealed_object(Digest::try_from(digest).map_err(|_| Error::PinStale)?)?;
    let private = Private::try_from(private).map_err(|_| Error::PinStale)?;
    let parent = parent(&mut ctx)?;
    let object = ctx
        .execute_with_session(Some(AuthSession::Password), |ctx| {
            ctx.load(parent, private, public)
        })
        .map_err(refusal)?;
    ctx.tr_set_auth(
        object.into(),
        Auth::try_from(pin.as_bytes()).map_err(refusal)?,
    )
    .map_err(refusal)?;
    protected_session(&mut ctx, parent, false)?;
    let data = ctx.unseal(object.into()).map_err(refusal)?;
    Ok(Zeroizing::new(data.value().to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_weak_policy_and_reserves_the_last_attempt() {
        for (limit, interval) in [(0, 600), (1, 600), (65, 600), (32, 0), (32, 599)] {
            assert!(matches!(
                check_policy(limit, interval, 0),
                Err(Error::PinUnavailable)
            ));
        }
        assert!(check_policy(32, 600, 30).is_ok());
        assert!(matches!(check_policy(32, 600, 31), Err(Error::PinBlocked)));
        assert!(matches!(
            check_policy(32, 600, u32::MAX),
            Err(Error::PinBlocked)
        ));
    }
}
