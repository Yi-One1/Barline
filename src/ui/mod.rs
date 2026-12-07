//! UI 层：窗口过程、命中测试、交互状态机、右键菜单、消息泵。

pub mod flyout;
pub mod hit;
pub mod interaction;
pub mod menu;
pub mod tray;
pub mod widget_wnd;

use windows::core::Result;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, TranslateMessage, MSG,
};

/// 标准 Win32 消息泵。返回退出码。
///
/// 就是教科书版本，**不给菜单动画留任何钩子**：v1.20.0 第五次修正的实证是
/// 线程上随时会有 600ms 级的活（主题采样、心跳、`UpdateLayeredWindow`），
/// 任何「空闲时顺便推一帧」的写法都会被这些活挤掉，180ms 的入场只剩两帧。
/// 菜单动画改在自己的消息处理里同步跑完（`flyout::run_open_animation`）。
pub fn run_message_loop() -> i32 {
    let mut msg = MSG::default();
    loop {
        // SAFETY: msg 是本地栈结构体；hwnd 传 None 表示接收本线程所有窗口的消息。
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if r.0 == 0 {
            crate::log_info!("收到 WM_QUIT，消息泵退出");
            return msg.wParam.0 as i32;
        }
        if r.0 < 0 {
            crate::log_err!("GetMessageW 返回错误（{}），消息泵退出", r.0);
            return -1;
        }
        // SAFETY: msg 由 GetMessageW 填充。
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// 注册窗口类并创建消息窗。返回消息窗句柄。
pub fn install(
    hinstance: windows::Win32::Foundation::HINSTANCE,
) -> Result<windows::Win32::Foundation::HWND> {
    widget_wnd::register_classes(hinstance)?;
    widget_wnd::create_msg_window(hinstance, 0)
}

#[cfg(test)]
mod tests {
    /// v1.20.0 第五次修正的接线锁：消息泵必须是标准 `GetMessage` 循环。
    /// 让泵去「顺手推帧」实测无效（帧被线程上 600ms 级的活挤掉），
    /// 只会让主循环多出分支、增加出错面。
    #[test]
    fn message_loop_stays_a_plain_get_message_loop() {
        let src = include_str!("mod.rs");
        let body = &src[..src.find("#[cfg(test)]").expect("必须有测试模块")];
        // 注释里会提到被删掉的旧写法，判据只看代码行。
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(code.contains("GetMessageW"), "必须是标准阻塞取消息");
        assert!(
            !code.contains("pump_frame"),
            "消息泵不再负责推动画帧"
        );
        assert!(
            !code.contains("next_frame_wait_ms"),
            "消息泵不再关心动画进度"
        );
    }
}
