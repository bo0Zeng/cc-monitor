//! 走一棵目录（只读）：全后端唯一造 `walkdir::WalkDir` 的地方（禁用名单在这一处放行）。
//! 交回的是没走过的那一份，调用方照旧配 `max_depth` · `min_depth` · `follow_links` · `sort_by_file_name`，再 `into_iter()`。

use std::path::Path;

/// 从 `root` 起走一棵目录（只读：只列名字与元数据，不开文件、不写盘）。
#[expect(
    clippy::disallowed_methods,
    reason = "走目录的唯一一口：只读列名字与元数据，别处经这里造"
)]
pub fn walk(root: impl AsRef<Path>) -> walkdir::WalkDir {
    walkdir::WalkDir::new(root)
}
