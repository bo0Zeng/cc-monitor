//! machines 的帧面：诊断信息在这一层，足迹进 `footprint/`。

pub mod footprint;
pub mod skill; // 单开的那一份 skill（ccm-machines）的内嵌表：登记处登它

pub mod diagnostics_face;
pub mod features_face; // 帧面 `features-matrix`（typed）：各台 × 各插件的成品 // 帧面 `diagnostics-report`（typed）：日志页「复制诊断信息」整段成品（壳只交它自己的三样事实）
