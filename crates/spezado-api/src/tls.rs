// SPDX-License-Identifier: AGPL-3.0-or-later
//! TLS for serving other devices: a certificate of this workspace's own, made once and kept, whose fingerprint the
//! pairing link carries – an app checks it instead of a certificate authority; a browser asks once whether to trust
//! it.

use std::sync::Arc;

use kernoid_codec::{hex, time::Time};
use kernoid_core::Sha256Hash;
use kernoid_crypt::pki::issue::{Algorithm, KeyPair, Params};
use kernoid_runtime::serve::https;
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer},
};
use spezado_service::Workspace;

use crate::ServeError;

/// How long the certificate holds: apps know it by its fingerprint, so a new one would unpair them all.
const VALID: i64 = 20 * 365 * 24 * 60 * 60;

/// Where the certificate and its key are kept, in hexadecimal DER, and for which host name.
const CERTIFICATE: &str = "tls-certificate";
const KEY: &str = "tls-key";
const HOST: &str = "tls-host";

/// The certificate of this workspace for `host`, made when there is none for it yet; the server's configuration and
/// the fingerprint, `sha256:` and the hash of the certificate in hexadecimal.
pub fn configuration(workspace: &Workspace, host: &str) -> Result<(Arc<ServerConfig>, String), ServeError> {
    let other = |e: &dyn std::fmt::Display| ServeError::Io(std::io::Error::other(e.to_string()));
    let stored = |key| workspace.workspace_setting(key).map_err(|e| other(&e));
    let (certificate, key) = match (stored(CERTIFICATE)?, stored(KEY)?, stored(HOST)?) {
        (Some(certificate), Some(key), Some(made_for)) if made_for == host => {
            (hex::decode(certificate).map_err(|e| other(&e))?, hex::decode(key).map_err(|e| other(&e))?)
        }
        _ => {
            let key = KeyPair::generate(Algorithm::EcdsaP256).map_err(|e| other(&e))?;
            let mut params = Params::new([host, "localhost"]);
            params.tls_server = true;
            params.not_after = Time::from_unix(params.not_before.unix() + VALID);
            let made = params.self_signed(&key).map_err(|e| other(&e))?;
            let (certificate, key) = (made.der().to_vec(), key.pkcs8_der().to_vec());
            let keep = |k, v: &[u8]| workspace.set_workspace_setting(k, &hex::encode(v)).map_err(|e| other(&e));
            keep(CERTIFICATE, &certificate)?;
            keep(KEY, &key)?;
            workspace.set_workspace_setting(HOST, host).map_err(|e| other(&e))?;
            (certificate, key)
        }
    };
    let fingerprint = Sha256Hash::of(&certificate).to_string();
    let (chain, key) = (vec![CertificateDer::from(certificate)], PrivatePkcs8KeyDer::from(key));
    let config = https(|builder| builder.with_single_cert(chain, PrivateKeyDer::Pkcs8(key))).map_err(|e| other(&e))?;
    Ok((config, fingerprint))
}
