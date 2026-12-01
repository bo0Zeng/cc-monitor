//! 内容摘要（SHA-256，64 位小写十六进制）：CAS 摘要形 `expect: {"sha256": …}` 的唯一算法住址。
//! 文件管理那一块（读交出去的摘要 · 写面比对 · 提交核暂存件）与原生那一块（两台之间复制 `transfer-copy` 的 SFTP 腿上传时边传边算）都用它，
//! 两块之间零互相依赖（文件管理那一块是独立的包，只引纯工具与平台两层），共用的只许住 `common/`。
//! 另一形是不防篡改、只答相同 / 不同的 FNV-1a 64（[`Fnv`] · [`fnv_digest`]）：资产目录 · skill 装记录 · cc-bus 装件 · 各号 MCP 登录的指纹都用它。

/// CAS 摘要形里十六进制串的长度：定义住线上类型那一侧（`Sha256Hex` 照它判）。
pub use cmd_wire::files::SHA256_HEX_LEN;

/// 字节 → 小写十六进制：实现住线上类型那一侧（`{"b16"}` 那一形也用它），后端各处（摘要 · 钥匙）经这里调同一份。
pub use cmd_wire::files::to_hex;

/// SHA-256 的**流式**那一形（`files::content_sha256` 同一个算法、同一种十六进制）：上传一边传一边算整份的摘要
/// （`control/files/transfer.rs::upload_to_staging`），提交那一侧对暂存件逐块读着算（`files::file_sha256`）—— 几个 G 的文件不整份进内存。
pub struct ContentDigest(ring::digest::Context);

impl ContentDigest {
    pub fn new() -> Self {
        ContentDigest(ring::digest::Context::new(&ring::digest::SHA256))
    }
    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }
    /// 64 位小写十六进制（[`to_hex`]）。
    pub fn finish(self) -> String {
        to_hex(self.0.finish().as_ref())
    }
}

impl Default for ContentDigest {
    fn default() -> Self {
        Self::new()
    }
}

/// 一段字节一次算完的 SHA-256（[`ContentDigest`] 喂一段即出），64 位小写十六进制。**纯**。
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut d = ContentDigest::new();
    d.update(bytes);
    d.finish()
}

#[cfg(test)]
#[path = "../../../tests/backend/common/digest_tests.rs"]
mod tests;

/// FNV-1a 64。每段先喂长度再喂字节 ⇒ 段与段之间不会粘成同一串。
#[derive(Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(cmd_wire::fnv::FNV64_BASIS)
    }
}

impl Fnv {
    /// 喂一段（带长度前缀）。
    pub fn part(&mut self, bytes: &[u8]) -> &mut Self {
        let h = cmd_wire::fnv::fnv1a64_from(self.0, &(bytes.len() as u64).to_le_bytes());
        self.0 = cmd_wire::fnv::fnv1a64_from(h, bytes);
        self
    }
    pub fn value(&self) -> u64 {
        self.0
    }
    pub fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// 一段原文的 FNV 摘要（16 位十六进制）：资产装时记、卸时比 · 各号 MCP 登录那一条的指纹，都是它。**纯**。
pub fn fnv_digest(text: &str) -> String {
    let mut f = Fnv::default();
    f.part(text.as_bytes());
    f.hex()
}

/// JSON 的规范写法：对象按键排序（不依赖 `serde_json` 开没开 `preserve_order`）。资产目录的摘要与装记录的 MCP 摘要同用这一份。
pub fn canonical(v: &serde_json::Value) -> String {
    use serde_json::Value;
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let body: Vec<String> = keys
                .iter()
                .map(|k| format!("{}:{}", Value::String((*k).clone()), canonical(&m[*k])))
                .collect();
            format!("{{{}}}", body.join(","))
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        other => other.to_string(),
    }
}
