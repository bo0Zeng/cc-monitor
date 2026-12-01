//! assets 的帧面：资产目录 · 资产同步 · 扩展 · MCP 列表。

pub mod assets_sync_face; // 帧面 `assets-sync`（typed）：沿池里那条 SSH 同步资产目录，本体在 assets/asset_sync.rs
pub mod catalog_face; // 资产目录那一族四条（typed）：assets-catalog · assets-catalog-merge · ext-note-set · ext-list-here
pub mod ext_hub_face; // 两台之间「装」那一件的枢纽那一对（typed）：ext-hub-preview · ext-hub-apply
pub mod ext_list_face; // 设置「扩展」页那几条（typed）：ext-list · ext-uninstall-preview / -apply
pub mod mcp_read_face; // 帧面 `mcp-read`（typed）：这台机器的 MCP 列表成品
pub mod skill; // 单开的那一份 skill（ccm-assets）的内嵌表：登记处登它
