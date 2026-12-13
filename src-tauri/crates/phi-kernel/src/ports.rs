pub trait ClockPort: Send + Sync {
    fn now_rfc3339(&self) -> String;
}

pub trait IdPort: Send + Sync {
    fn new_id(&self, prefix: &str) -> String;
}

pub trait JournalPort: Send + Sync {
    fn append(&self, line: &str) -> Result<(), String>;
    fn read_all(&self) -> Result<Vec<String>, String>;
}

pub trait BlobPort: Send + Sync {
    fn put(&self, bytes: &[u8]) -> Result<String, String>;
    fn get(&self, content_ref: &str) -> Result<Vec<u8>, String>;
}

pub trait LogPort: Send + Sync {
    fn info(&self, msg: &str);
    fn warn(&self, msg: &str);
    fn error(&self, msg: &str);
}
