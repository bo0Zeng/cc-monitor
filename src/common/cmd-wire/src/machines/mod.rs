//! machines 功能的线上类型：安装与卸载远程后端（[`deploy`]）、建立连接的核心类型（[`dial`]）、插件按机器开关（[`features`]）、
//! 占用查询中 monitor 提供的事实（[`footprint`]）。标识目标机器的公共类型位于包根 `machine`。

pub mod deploy;
pub mod dial;
pub mod features;
pub mod footprint;
