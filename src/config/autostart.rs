//! 开机自启（PRD P1-06，`ARCHITECTURE.md` §14.1 / D8）。
//!
//! 一律走 Win32 Registry API —— **绝不调用 `reg.exe`**
//! （本机安全策略禁用 `reg.exe`，且子进程方式本身也不该用在常驻程序里）。
//!
//! 键：`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`，值名 `Barline`，
//! 值内容为 `"<exe 绝对路径>" --autostart`（exe 带引号，路径含空格也安全；
//! 尾部参数供「启动时最小化」判断本次是不是开机自启拉起，v1.19.0 / G4）。

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("Barline");

/// 自启命令行尾部的标记参数（v1.19.0 / G4 需求 12）。
pub const AUTOSTART_ARG: &str = "--autostart";

/// RAII：保证 `RegCloseKey` 一定被调用。
struct KeyGuard(HKEY);

impl Drop for KeyGuard {
    fn drop(&mut self) {
        // SAFETY: 句柄来自成功的 RegOpenKeyExW，且本类型不 Clone/Copy，只关闭一次。
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn open_run_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<KeyGuard> {
    let mut key = HKEY::default();
    // SAFETY: 子键名是静态 NUL 结尾宽字符串；key 是本地栈变量，写出范围合法。
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, access, &mut key) };
    if rc == ERROR_SUCCESS {
        Some(KeyGuard(key))
    } else {
        crate::log_warn!("RegOpenKeyExW(Run) 失败，Win32 错误码 {}", rc.0);
        None
    }
}

/// 当前是否已启用自启。
///
/// 不只判断「值存在」，还要把值内容与当前 exe 路径比对——用户可能把 exe 挪了位置，
/// 那时旧的 Run 值其实已经失效（PRD P1-06 要求校验真实状态）。
pub fn is_enabled() -> bool {
    let Some(key) = open_run_key(KEY_QUERY_VALUE) else {
        return false;
    };

    // 先问需要多大缓冲
    let mut size: u32 = 0;
    // SAFETY: lpdata 传 None 只查询大小；lpcbdata 指向本地变量。
    let rc = unsafe {
        RegQueryValueExW(
            key.0,
            VALUE_NAME,
            None,
            None,
            None,
            Some(&mut size as *mut u32),
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return false;
    }
    if rc != ERROR_SUCCESS || size == 0 {
        return false;
    }

    let mut buf = vec![0u8; size as usize];
    let mut kind = REG_SZ;
    // SAFETY: buf 长度 ≥ size，RegQueryValueExW 最多写 size 字节，不会越界。
    let rc = unsafe {
        RegQueryValueExW(
            key.0,
            VALUE_NAME,
            None,
            Some(&mut kind as *mut _),
            Some(buf.as_mut_ptr()),
            Some(&mut size as *mut u32),
        )
    };
    if rc != ERROR_SUCCESS {
        return false;
    }

    // 值内容是 UTF-16LE 字节流
    let words: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let stored_raw = crate::platform::wide::from_wide(&words);
    let stored = exe_from_run_value(&stored_raw);

    match std::env::current_exe() {
        Ok(exe) => {
            let exe = exe.to_string_lossy();
            let same = stored.eq_ignore_ascii_case(&exe);
            if !same {
                crate::log_info!("自启项存在但指向别处：registry=\"{stored}\" 当前=\"{exe}\"");
            } else if !stored_raw.contains(AUTOSTART_ARG) {
                // v1.19.0（G4 需求 12）：老版本写下的值没有 `--autostart`，
                // 无法分辨「开机拉起」与「用户手动启动」——原地重写一次自愈。
                crate::log_info!("自启项缺少 {AUTOSTART_ARG} 参数，就地重写");
                let _ = enable();
            }
            same
        }
        Err(_) => !stored.is_empty(),
    }
}

/// 从 Run 值内容里取出可执行的路径部分（丢掉引号与尾部参数）。
///
/// 输入形如 `"C:\Program Files\Barline\barline.exe" --autostart`，
/// 或老版本 / 手改过的 `"C:\Apps\barline.exe"` / `C:\Apps\barline.exe`。
pub fn exe_from_run_value(stored: &str) -> &str {
    let s = stored.trim();
    if let Some(rest) = s.strip_prefix('"') {
        return rest.split('"').next().unwrap_or("").trim();
    }
    s.split_whitespace().next().unwrap_or("")
}

/// 本次进程是否由开机自启拉起（命令行含 `--autostart`）。
///
/// 只做参数匹配，不查注册表：用户手动从托盘 / 资源管理器启动时不应命中。
pub fn started_by_autostart() -> bool {
    std::env::args().any(|a| a.eq_ignore_ascii_case(AUTOSTART_ARG))
}

/// 启用 / 停用自启。返回是否成功。
pub fn set_enabled(enabled: bool) -> bool {
    if !enabled {
        return disable();
    }
    enable()
}

/// 启动期对齐判据：配置要求开启、且 Run 项当前不可用（缺失 / 指向别处 / 缺 `--autostart`）。
///
/// 配置为关时恒为 `false`——此时**绝不主动删除 Run 值**：Windows 任务管理器
/// 可以把自启项禁用而保留值，删除会覆盖用户在系统层的选择。
///
/// `preview_build` 为真（`1. 一键启动预览.bat` 设置的 `BARLINE_PREVIEW=1`）时
/// 同样不写：预览跑的是 `target\release\barline.exe`，写进去会让用户的 Run 项
/// 指向构建产物，下次开机启动的是旧 exe。
pub fn needs_startup_write(
    config_enabled: bool,
    registry_enabled: bool,
    preview_build: bool,
) -> bool {
    config_enabled && !registry_enabled && !preview_build
}

fn enable() -> bool {
    let value = run_command();
    if value.is_empty() {
        crate::log_err!("取当前 exe 路径失败，无法设置自启");
        return false;
    }
    let wide = crate::platform::wide::to_wide(&value);
    let bytes: Vec<u8> = wide.iter().flat_map(|w| w.to_le_bytes()).collect();

    let Some(key) = open_run_key(KEY_SET_VALUE) else {
        return false;
    };
    // SAFETY: 值名静态合法；bytes 是宽字符串的 LE 字节视图，长度 = 2*wide.len()。
    let rc: WIN32_ERROR = unsafe {
        RegSetValueExW(key.0, VALUE_NAME, None, REG_SZ, Some(bytes.as_slice()))
    };
    if rc == ERROR_SUCCESS {
        crate::log_info!("已启用开机自启：{value}");
        true
    } else {
        crate::log_err!("RegSetValueExW 失败，Win32 错误码 {}", rc.0);
        false
    }
}

fn disable() -> bool {
    let Some(key) = open_run_key(KEY_SET_VALUE) else {
        return false;
    };
    // SAFETY: 值名静态合法；删除不存在的值只会返回 ERROR_FILE_NOT_FOUND，视为成功。
    let rc = unsafe { RegDeleteValueW(key.0, VALUE_NAME) };
    if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
        crate::log_info!("已停用开机自启");
        true
    } else {
        crate::log_err!("RegDeleteValueW 失败，Win32 错误码 {}", rc.0);
        false
    }
}

/// 便于测试 / 日志：自启项应写入的完整命令（exe 带引号 + `--autostart`）。
pub fn run_command() -> String {
    match std::env::current_exe() {
        Ok(p) => format!("\"{}\" {}", p.display(), AUTOSTART_ARG),
        Err(_) => String::new(),
    }
}

/// 便于测试 / 日志：自启项里的 exe 路径（带引号，不含参数）。
pub fn current_exe_quoted() -> String {
    match std::env::current_exe() {
        Ok(p) => format!("\"{}\"", p.display()),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_exe_path_is_quoted() {
        let s = current_exe_quoted();
        // 测试进程一定有路径
        assert!(s.starts_with('"'));
        assert!(s.ends_with('"'));
    }

    #[test]
    fn run_command_carries_autostart_flag() {
        let s = run_command();
        assert!(s.starts_with('"'), "exe 必须带引号：{s}");
        assert!(
            s.ends_with(&format!(" {}", AUTOSTART_ARG)),
            "自启命令必须带标记参数：{s}"
        );
        // 引号闭合后才出现参数，路径里含空格也不会把参数并进路径
        assert!(s.contains(&format!("\" {AUTOSTART_ARG}")), "{s}");
    }

    /// 值内容解析：带参数 / 只有带引号路径 / 裸路径 三种写法都要取回干净路径。
    #[test]
    fn run_value_parsing_strips_quotes_and_flags() {
        let p = r"C:\Program Files\Barline\barline.exe";
        assert_eq!(exe_from_run_value(&format!("\"{p}\" --autostart")), p);
        assert_eq!(exe_from_run_value(&format!("\"{p}\"")), p);
        // 裸路径只支持不含空格的情形（含空格必须带引号，Windows 侧手工写入也不会这么写）
        let bare = r"C:\Apps\barline.exe";
        assert_eq!(exe_from_run_value(&format!(" {bare} ")), bare);
        assert_eq!(exe_from_run_value("\"\""), "");
    }

    /// 本进程由 `cargo test` 拉起，必然没有 `--autostart`。
    #[test]
    fn test_process_is_not_flagged_as_autostart_launch() {
        assert!(!started_by_autostart());
    }

    #[test]
    fn read_only_query_does_not_panic() {
        // 只读查询；若本机自启项是老格式，`is_enabled` 会就地补参数（幂等写注册表）。
        let _ = is_enabled();
    }

    /// 本轮（G2）：启动期只在「配置要开、注册表不可用」时补写；
    /// 配置为关时绝不触碰注册表；预览构建一律跳过。
    #[test]
    fn startup_write_needs_config_on_and_registry_off() {
        assert!(
            needs_startup_write(true, false, false),
            "新配置首次启动必须补写"
        );
        assert!(
            !needs_startup_write(true, true, false),
            "已经启用时不要每次启动都重写"
        );
        assert!(
            !needs_startup_write(false, true, false),
            "配置为关时绝不能删除用户/系统保留的 Run 值"
        );
        assert!(!needs_startup_write(false, false, false));
        assert!(
            !needs_startup_write(true, false, true),
            "预览构建不得把 Run 项改指向 target\\release"
        );
    }
}
