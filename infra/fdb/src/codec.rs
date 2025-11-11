use serde::de::DeserializeOwned;
use serde::Serialize;

/// การเข้ารหัส MessagePack (named fields) สำหรับจัดเก็บค่าใน FoundationDB
pub fn encode_val<T>(value: &T) -> Result<Vec<u8>, CodecError>
where
    T: Serialize,
{
    rmp_serde::to_vec_named(value).map_err(CodecError::from)
}

/// การถอดรหัส MessagePack จาก bytes
pub fn decode_val<T>(bytes: &[u8]) -> Result<T, CodecError>
where
    T: DeserializeOwned,
{
    rmp_serde::from_slice(bytes).map_err(CodecError::from)
}

#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    #[error("encode MessagePack ล้มเหลว: {0}")]
    Encode(#[from] rmp_serde::encode::Error),
    #[error("decode MessagePack ล้มเหลว: {0}")]
    Decode(#[from] rmp_serde::decode::Error),
}
