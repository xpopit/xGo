use uuid::Uuid;

/// ตัวช่วยสร้าง key แบบ path `/segment/...` ที่รักษา order ตาม lexicographical
#[derive(Debug, Clone, Default)]
pub struct KeyBuilder {
    buffer: Vec<u8>,
}

impl KeyBuilder {
    pub fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    pub fn from_root(root: &str) -> Self {
        let mut builder = Self::new();
        builder.push_str(root);
        builder
    }

    fn push_separator(&mut self) {
        if self.buffer.is_empty() {
            self.buffer.push(b'/');
        } else if self.buffer.last().copied() != Some(b'/') {
            self.buffer.push(b'/');
        }
    }

    pub fn push_str(&mut self, segment: &str) -> &mut Self {
        self.push_separator();
        self.buffer.extend_from_slice(segment.as_bytes());
        self
    }

    pub fn push_bytes(&mut self, segment: &[u8]) -> &mut Self {
        self.push_separator();
        self.buffer.extend_from_slice(segment);
        self
    }

    pub fn push_u64(&mut self, value: u64) -> &mut Self {
        self.push_separator();
        self.buffer.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn push_i64(&mut self, value: i64) -> &mut Self {
        self.push_separator();
        self.buffer.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn push_uuid(&mut self, value: Uuid) -> &mut Self {
        self.push_bytes(value.as_bytes());
        self
    }

    pub fn to_vec(&self) -> Vec<u8> {
        self.buffer.clone()
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buffer
    }

    pub fn range_prefix(&self) -> (Vec<u8>, Vec<u8>) {
        let mut end = self.buffer.clone();
        end.push(0xFF);
        (self.buffer.clone(), end)
    }

    pub fn join_str<I, S>(segments: I) -> Vec<u8>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut builder = Self::new();
        for segment in segments {
            builder.push_str(segment.as_ref());
        }
        builder.to_vec()
    }
}
