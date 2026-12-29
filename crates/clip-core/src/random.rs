use crate::Error;

/// `N` byte acak dari sistem operasi. Semua kunci, nonce, dan nomor perangkat berasal dari sini.
pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).map_err(|_| Error::Random)?;
    Ok(out)
}
