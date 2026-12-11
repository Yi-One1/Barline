//! 曲栏 Barline —— 入口。
//!
//! 启动顺序**不能变**（`ARCHITECTURE.md` T01 第 5 条）：
//! ```text
//! log::init()                                   // 最先，后续任何失败都能记日志
//! install_panic_log()
//! platform::init_config_root()                  // 定配置根（exe 同级），搬老配置
//! SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)
//! single_instance::acquire()                    // 已有实例 → 唤起并 ExitProcess(0)
//! ComApartment::sta()                           // RAII，Drop 时 CoUninitialize
//! App::bootstrap()                              // 建窗口 / 渲染器 / 媒体线程（内含 Config::load）
//! message_loop()
//! ```

// 零 warning 是 M1 的硬门槛。任何新增告警都会让 `cargo build` 直接失败。
#![deny(warnings)]
// dead_code 仍需整体放行——**但这次有实数了**。
//
// v1.11.0：本轮实测「摘掉这一行」时编译器一次报出 **35 项**零引用符号
// （`cargo check` 输出，未计 `#[cfg(test)]` 内的使用），远超此前人工盘点的 6 项。
// 这说明靠 `rg` 逐符号找死码的方法确实不可靠；但一次清 35 项属于跨模块大改，
// 会把这轮「低风险收尾」变成高风险重构，所以本轮**只删已逐条复核的 6 项**
// （App::sink / App::msg_hwnd / ProviderChain::new / net::get / RectF::inset /
// provider 测试区 stub），其余 35 项连同清单列进 `deliverables/gstack/` 的分诊报告，
// 单独立项再清。
//
// **坑（本轮实测踩到）**：`cargo check` **不编译 `#[cfg(test)]`**，所以「只被测试用到」
// 的辅助函数在它的输出里也显示为「never used」。本轮按清单删掉 `net::get` 后
// `cargo check` 依然全绿，直到 `cargo test` 才报三条 `cannot find function get`。
// 判死码必须看**测试目标**（`-Task test` 的编译结果），否则会误删测试脚手架。
//
// **v1.14.4 实测结论（上面 35 项的下文）**：临时注释掉本行 → `build.ps1 -Task check`
// 一次报 41 组零引用；再编译**测试目标**取交集后，真正的「全目标零引用」只剩 6 组
// （`Tray` 相关的 3 组已在本轮接回调用点、转为活代码，现余 3 组），
// 且全部属于下面的刻意留档。其余 35 组都是「只被 `#[cfg(test)]` 或 `build.rs`
// （双编译 `icon_geom.rs`）用到」——按单目标输出删就会打断测试 / 构建。
// 本轮已删掉其中真正无主的 7 组（`LyricRequest::retry`、`HotkeyManager::is_active`、
// `NetError::as_str`、`Renderer::size`、`BackgroundMode::as_str`、`TextKind::Hud`
// 及其专属 `hud` 格式、测试里没人用的 `test_index`），并把 `Tray::sync_theme`
// 接回 `App::on_setting_changed`（原文档说有调用、实际没有）。本行因此继续保留。
//
// 已知的刻意留档（带局部 `#[allow(dead_code)]` 或依赖本行）：
//   - `media::launch::tray_click_activate`（用户裁决搁置的托盘激活实测实现）；
//   - `app::start_msg_timer` / `kill_msg_timer`（成对预留的幂等入口，刻意不成单）；
//   - `SessionSubscriptions` 的 props / playback / timeline 三个事件句柄（RAII 必须留）；
//   - `MediaSource::Wasapi` / `MediaSessionInfo::source`（ARCHITECTURE §8 兜底链路占位）。
#![allow(dead_code)]
// GUI 程序：不弹控制台窗口。日志一律走文件。
#![windows_subsystem = "windows"]

mod app;
mod config;
mod event;
mod hotkey;
mod i18n;
mod log;
mod lyric;
mod media;
mod platform;
mod render;
mod settings;
mod storage;
mod taskbar;
mod ui;
mod update;

use app::App;
use platform::com::ComApartment;

fn main() {
    // ---- 0. 预览模式：附着到启动它的 cmd 控制台 ----
    // 关闭 cmd 窗口时 Windows 会向附着进程发送 CTRL_CLOSE_EVENT，默认处理是终止进程；
    // 这样「一键启动预览.bat」的窗口一关，曲栏也跟着退出。正常启动没有这个环境变量。
    if std::env::var_os("BARLINE_PREVIEW").is_some() {
        // SAFETY: AttachConsole 只接收一个进程 id；失败（父进程没有控制台）时返回错误，
        // 忽略即可，不影响正常启动。
        unsafe {
            let _ = windows::Win32::System::Console::AttachConsole(
                windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
            );
        }
    }

    // ---- 1. 日志（必须最先）----
    log::init();
    // panic 也要落盘：这是 Windows GUI 程序，没有控制台，默认的 panic 输出没人看得见。
    // v1.20.0 / G5 就是靠「日志里没有『菜单弹出』」才定位到 `SetCapture` 那行的
    // use-after-free——有了这条，下次再有崩溃能直接拿到位置。
    install_panic_log();
    // 配置根（v2.0.0）：`<exe 同级>`，老配置在这里静默迁移。
    // **必须在任何 Config::load 之前**，否则会读到错误的位置。
    platform::init_config_root();
    log_info!(
        "================ 曲栏 Barline v{} 启动 ================",
        env!("CARGO_PKG_VERSION")
    );
    log_info!(
        "构建：profile={} rustc={} 配置根={} 日志={}",
        if cfg!(debug_assertions) { "debug" } else { "release" },
        rustc_version_hint(),
        platform::config_root().display(),
        log::current_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| String::from("(未打开)"))
    );

    // ---- 1.5 更新包清理（v2.0.0 / G3）----
    // 自动更新装完那一刻删不掉自己（安装包正在运行），所以放在启动期清：
    // `<exe 同级>\temp` 下所有 `barline-update-*` 目录，删不掉的下次再试。
    let (stale_removed, stale_failed) = update::cleanup_stale();
    if stale_failed > 0 {
        log_warn!(
            "更新包清理：{stale_removed} 个已删，{stale_failed} 个仍被占用（下次启动再试）"
        );
    }

    // ---- 2. DPI 感知（必须在创建任何窗口之前）----
    let dpi_ok = platform::dpi::set_process_dpi_aware();
    log_info!(
        "SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2) = {}",
        if dpi_ok { "成功" } else { "失败（可能已被清单/更早调用锁定）" }
    );

    // ---- 3. 单实例 ----
    if !platform::single_instance::acquire() {
        platform::single_instance::wake_existing();
        log_info!("第二个实例：已唤起主实例，本进程立即退出");
        log::flush();
        std::process::exit(0);
    }

    // ---- 4. COM STA（UI 线程）----
    let com = ComApartment::sta();
    match com.as_ref() {
        Some(c) if c.is_active() => log_info!("CoInitializeEx(STA) 成功"),
        _ => log_warn!("CoInitializeEx(STA) 未生效（继续运行，WebView2 可能受影响）"),
    }

    // ---- 5. 组装 ----
    let app_ptr = match App::bootstrap() {
        Ok(p) => p,
        Err(e) => {
            log_err!("启动失败：{e}");
            log::flush();
            std::process::exit(1);
        }
    };

    // ---- 6. 消息泵 ----
    let exit_code = ui::run_message_loop();

    // ---- 7. 收尾 ----
    // SAFETY: app_ptr 由 App::bootstrap 通过 Box::into_raw 产生，此处是唯一一次回收；
    // 消息泵已退出，不会再有任何窗口过程使用它。
    unsafe { App::shutdown(app_ptr) };
    drop(com);
    log_info!("进程退出，退出码 {exit_code}");
    log::flush();
    std::process::exit(exit_code);
}

/// 把 panic 也写进日志文件，并保留默认输出。
///
/// `windows_subsystem = "windows"` 下没有控制台，默认的 panic 打在 stderr 上等于消失；
/// 真机崩溃时只能看到「日志突然断在某一行」。有了这条，日志里会直接出现
/// `panic: <message> @ <file>:<line>`，定位不用再靠猜。
fn install_panic_log() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "?".to_owned());
        crate::log_err!("panic: {info} @ {location}");
        log::flush();
        previous(info);
    }));
}

/// 不引入额外依赖地拿到编译器版本：`rustc` 的版本在编译期不可直接读取，
/// 这里用 `RUSTC` 无关的常量替代，只记录标准库的 cfg 信息。
fn rustc_version_hint() -> &'static str {
    if cfg!(target_pointer_width = "64") {
        "x86_64-pc-windows-msvc"
    } else {
        "non-64bit"
    }
}
