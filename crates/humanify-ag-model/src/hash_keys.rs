//! The three hash key types (02 §2): what a correctness gate consumes is
//! what it gets — a `MatchKey` passed where an `IdentityKey` is required
//! does not compile. This is the compile-time form of exp046's near-miss
//! (vendor byte-reuse keyed on the blurred hash would have shipped the
//! prior release's endpoints).

/// The literal-blurred structural hash (`structuralHash`): same-length
/// string swaps do not move it; number magnitudes only.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct MatchKey(pub [u8; 16]);

/// The literal-verbatim hash (`statementHash`): any literal byte moves it.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct IdentityKey(pub [u8; 16]);

/// The vendor factory's structural signature.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct VendorSignature(pub [u8; 16]);

impl MatchKey {
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}
impl IdentityKey {
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}
impl VendorSignature {
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// sha256 of `data`, lowercase hex: the one spelling of every digest the
/// pipeline writes or compares.
pub fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    sha256_hex_prefix(data, 32)
}

/// The first `bytes` bytes of the sha256 of `data`, lowercase hex (8 for
/// the 16-hex structural and content hashes).
pub fn sha256_hex_prefix(data: impl AsRef<[u8]>, bytes: usize) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data.as_ref())[..bytes]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
