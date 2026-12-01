//! AT-SPI：经屏的会话总线问 `org.a11y.Bus` 要无障碍总线的地址，从注册表的根往下走，交回此刻的控件树（只走显示着的）。
//! 只在 Linux 编（`hands/mod.rs` 那一行 `#[cfg(target_os = "linux")]` 选进来）。拿不到 ⇒ `None`（没有树，核心落到画布）。

use super::tree::{Rect, Tree, Widget, Window, ATSPI};
use atspi::proxy::accessible::AccessibleProxy;
use atspi::proxy::component::ComponentProxy;
use atspi::zbus;
use atspi::{CoordType, State};
use std::collections::{BTreeMap, VecDeque};

/// 一次至多走这么多个节点。
const NODES_MAX: usize = 3000;
/// 至多走这么深。
const DEPTH_MAX: u16 = 40;
/// 取进标记的属性名（`accessible-id` 另取）。
const MARK_ATTRS: [&str; 4] = ["id", "data-src", "data-key", "resource-id"];

/// 连着一块屏的无障碍总线（连一次，之后每次取树复用）。
pub struct Atspi {
    conn: zbus::Connection,
}

/// 角色是可交互的那几种（另：状态带可获焦点的也算）。
fn interactive_role(role: &str) -> bool {
    matches!(
        role,
        "push button"
            | "button"
            | "toggle button"
            | "check box"
            | "radio button"
            | "menu item"
            | "check menu item"
            | "radio menu item"
            | "list item"
            | "combo box"
            | "text"
            | "entry"
            | "password text"
            | "link"
            | "page tab"
            | "slider"
            | "spin button"
            | "table cell"
            | "tree item"
            | "menu"
    )
}

impl Atspi {
    /// 经会话总线地址连上无障碍总线。屏没起会话总线 · 问不到 ⇒ `None`。
    pub async fn connect(session_bus: &str) -> Option<Atspi> {
        if session_bus.is_empty() {
            return None;
        }
        let sess = zbus::connection::Builder::address(session_bus)
            .ok()?
            .build()
            .await
            .ok()?;
        let reply = sess
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.a11y.Bus"),
                "GetAddress",
                &(),
            )
            .await
            .ok()?;
        let addr: String = reply.body().deserialize().ok()?;
        let conn = zbus::connection::Builder::address(addr.as_str())
            .ok()?
            .build()
            .await
            .ok()?;
        Some(Atspi { conn })
    }

    /// 一个节点（总线上的名字 · 对象路径）的无障碍代理；建不起来 ⇒ `None`。
    pub(crate) async fn proxy(&self, dest: &str, path: &str) -> Option<AccessibleProxy<'static>> {
        AccessibleProxy::builder(&self.conn)
            .destination(dest.to_string())
            .ok()?
            .path(path.to_string())
            .ok()?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .ok()
    }

    async fn extents(&self, dest: &str, path: &str) -> Option<Rect> {
        let c = ComponentProxy::builder(&self.conn)
            .destination(dest.to_string())
            .ok()?
            .path(path.to_string())
            .ok()?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .ok()?;
        let (x, y, w, h) = c.get_extents(CoordType::Screen).await.ok()?;
        Some(Rect { x, y, w, h })
    }

    /// 此刻的树；一个窗口都没有 ⇒ `None`。
    pub async fn tree(&self) -> Option<Tree> {
        let root = self
            .proxy("org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root")
            .await?;
        // 队里一项：（目标 · 路径 · 深度 · 所在程序名 · 所在窗口）。
        let mut q: VecDeque<(String, String, String, u16, String, Option<Window>)> =
            VecDeque::new();
        for app in root.get_children().await.ok()? {
            let (Some(dest), path) = (app.name_as_str(), app.path_as_str()) else {
                continue;
            };
            q.push_back((
                dest.to_string(),
                path.to_string(),
                String::new(),
                0,
                String::new(),
                None,
            ));
        }
        let mut widgets = Vec::new();
        let mut seen = 0usize;
        while let Some((dest, path, trail, depth, app, window)) = q.pop_front() {
            seen += 1;
            if seen > NODES_MAX {
                break;
            }
            let Some(p) = self.proxy(&dest, &path).await else {
                continue;
            };
            let role = p.get_role_name().await.unwrap_or_default();
            let name = p.name().await.unwrap_or_default();
            if depth == 0 {
                // 程序那一层：只认它的名字，往下走它的窗口。
                for ch in p.get_children().await.unwrap_or_default() {
                    if let Some(d) = ch.name_as_str() {
                        q.push_back((
                            d.to_string(),
                            ch.path_as_str().to_string(),
                            String::new(),
                            1,
                            name.clone(),
                            None,
                        ));
                    }
                }
                continue;
            }
            let states = p.get_state().await.unwrap_or_default();
            if !states.contains(State::Showing) {
                continue;
            }
            let rect = self.extents(&dest, &path).await.unwrap_or_default();
            let seg = format!("{role}「{name}」");
            let trail = if trail.is_empty() {
                seg
            } else {
                format!("{trail}/{seg}")
            };
            let window = window.unwrap_or(Window {
                app: app.clone(),
                title: name.clone(),
                rect,
            });
            let mut marks = BTreeMap::new();
            if let Ok(id) = p.accessible_id().await {
                if !id.is_empty() {
                    marks.insert("accessible-id".to_string(), id);
                }
            }
            if let Ok(attrs) = p.get_attributes().await {
                for k in MARK_ATTRS {
                    if let Some(v) = attrs.get(k).filter(|v| !v.is_empty()) {
                        marks.insert(k.to_string(), v.clone());
                    }
                }
            }
            widgets.push(Widget {
                interactive: interactive_role(&role) || states.contains(State::Focusable),
                focused: states.contains(State::Focused),
                role,
                name,
                rect,
                marks,
                window: window.clone(),
                path: trail.clone(),
                depth,
            });
            if depth < DEPTH_MAX {
                for ch in p.get_children().await.unwrap_or_default() {
                    if let Some(d) = ch.name_as_str() {
                        q.push_back((
                            d.to_string(),
                            ch.path_as_str().to_string(),
                            trail.clone(),
                            depth + 1,
                            app.clone(),
                            Some(window.clone()),
                        ));
                    }
                }
            }
        }
        (!widgets.is_empty()).then(|| Tree {
            adapter: ATSPI.to_string(),
            widgets,
        })
    }
}
