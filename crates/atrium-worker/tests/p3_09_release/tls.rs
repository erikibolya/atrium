//! Ephemeral self-signed Ed25519 end entity. No private key leaves memory.

use atrium_contracts::time::Timestamp;
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use std::sync::Arc;
use tokio_rustls::TlsAcceptor;

// Only the short structures required for this test certificate.
fn der(tag: u8, value: &[u8]) -> Vec<u8> {
    let len = u8::try_from(value.len()).unwrap();
    let mut out = vec![tag];
    if len >= 128 {
        out.push(0x81);
    }
    out.push(len);
    out.extend(value);
    out
}

fn bits(bytes: &[u8]) -> Vec<u8> {
    der(3, &[&[0][..], bytes].concat())
}

fn validity() -> Vec<u8> {
    let now = Timestamp::now().unwrap().unix_millis();
    let utc = |offset| {
        let time = Timestamp::from_unix_millis(now + offset)
            .unwrap()
            .as_rfc3339();
        let digits = time[2..19].replace(['-', 'T', ':'], "");
        der(0x17, format!("{digits}Z").as_bytes())
    };
    der(0x30, &[utc(-60_000), utc(300_000)].concat())
}

pub(super) fn endpoint(wrong_san: bool) -> (TlsAcceptor, reqwest::Certificate) {
    let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let key = Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap();
    let algorithm = der(0x30, &[6, 3, 0x2b, 0x65, 0x70]); // id-Ed25519
    let name = der(0x30, b"\x31\x0c\x30\x0a\x06\x03\x55\x04\x03\x0c\x03tls");
    let ip = [127, 0, 0, if wrong_san { 2 } else { 1 }];
    let san = der(0x30, &der(0x87, &ip));
    let extension = der(0x30, &[der(6, &[0x55, 0x1d, 0x11]), der(4, &san)].concat());
    let tbs = der(
        0x30,
        &[
            der(0xa0, &[2, 1, 2]), // v3
            der(2, &[1]),
            algorithm.clone(),
            name.clone(),
            validity(),
            name,
            der(
                0x30,
                &[algorithm.clone(), bits(key.public_key().as_ref())].concat(),
            ),
            der(0xa3, &der(0x30, &extension)),
        ]
        .concat(),
    );
    let signature = bits(key.sign(&tbs).as_ref());
    let cert = der(0x30, &[tbs, algorithm, signature].concat());
    let root = reqwest::Certificate::from_der(&cert).unwrap();
    // Use the workspace's existing ring provider for this ephemeral test endpoint.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let server = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert)],
            PrivatePkcs8KeyDer::from(doc.as_ref().to_vec()).into(),
        )
        .unwrap();
    (TlsAcceptor::from(Arc::new(server)), root)
}
