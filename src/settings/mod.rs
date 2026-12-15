//! 设置页。
//!
//! ```text
//! bridge.rs  JSON 协议解析 + 配置白名单写入（模块名沿用历史，内容只剩写入侧）
//! native/    纯手绘 Direct2D 的设置窗（唯二实现）
//! ```
//!
//! v2.6.0 起设置页不再有 HTML/CSS/JS + WebView2：窗口、控件、文案、交互全在
//! `native/` 里，发布产物只依赖系统自带的 Direct2D / DirectWrite。

pub mod bridge;
pub mod native;