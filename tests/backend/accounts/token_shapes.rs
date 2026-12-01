//! 日志里像令牌的形状：账号域判据共用的一份探测（续期日志 · 上游拒了的那一行都照它判「没有令牌形状」）。
//! 只在测试档编进账号域那个包（包根挂它）。

/// 一段字里像令牌的那几截：按令牌字符切成串，一串里 `sk-` 起头 · 含 `sk-ant` · 24 字以上 · 有 8-4-4-4-12 那一形，四样任一就算一处。
pub(crate) fn token_shapes(text: &str) -> Vec<String> {
    let tok =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '+' | '/' | '=');
    text.split(|c: char| !tok(c))
        .filter(|run| {
            let parts: Vec<usize> = run.split('-').map(str::len).collect();
            run.starts_with("sk-")
                || run.contains("sk-ant")
                || run.chars().count() >= 24
                || parts.windows(5).any(|w| w == [8, 4, 4, 4, 12])
        })
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::token_shapes;

    /// ★ 四形各认得出（令牌与 uuid 都是造的），普通的一句日志不算。
    #[test]
    fn the_token_shape_detector_sees_every_shape_it_is_meant_to() {
        assert!(!token_shapes("sk-ant-oat01-Qm9vYmFyQmF6UXV4Q29yZ2VHcmF1bHRHYXJwbHk").is_empty());
        assert!(!token_shapes("x 8c1f3b2a-4d5e-4f60-9a7b-0c1d2e3f4a5b y").is_empty());
        assert!(!token_shapes("Qm9vYmFyQmF6UXV4Q29yZ2VHcmF1").is_empty());
        assert!(!token_shapes("x sk-short y").is_empty(), "sk- 起头的 key");
        assert!(!token_shapes("x zz-sk-ant-a y").is_empty(), "含 sk-ant");
        assert!(token_shapes(
            "[auth] 续期：号 b · 败 · 状态码 400 · 错误码 invalid_grant · 原因 refused"
        )
        .is_empty());
    }
}
