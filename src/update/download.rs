//! 更新安装包的 HTTPS 下载（G6）。
//!
//! 复用系统 WinHTTP：自动走系统代理、证书链与 TLS；GitHub Release 资产会 302 到
//! `objects.githubusercontent.com`，所以必须显式允许跨主机重定向。

use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

use crate::platform::wide::to_wide;

/// 安装包上限：正常约 5 MB，给到 256 MB 只作防御。
const MAX_BYTES: usize = 256 * 1024 * 1024;

struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: 句柄由 WinHttp* 返回且由本结构体独占，只关闭一次。
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// 把 `url` 下载到 `dest`。只接受 https。
pub fn to_file(url: &str, dest: &Path) -> Result<(), String> {
    let body = fetch(url, MAX_BYTES)?;
    std::fs::write(dest, &body)
        .map_err(|e| format!("下载失败：无法写入 {}（{e}）", dest.display()))?;
    crate::log_info!("更新：已下载 {} 字节 → {}", body.len(), dest.display());
    Ok(())
}

/// GET 一个文本接口（GitHub API 之类）。`max_bytes` 是响应体上限。
pub fn get_text(url: &str, max_bytes: usize) -> Result<String, String> {
    let body = fetch(url, max_bytes)?;
    String::from_utf8(body).map_err(|e| format!("响应不是 UTF-8（{e}）"))
}

/// 整个响应体读进内存。`to_file` / `get_text` 共用同一套 WinHTTP 流程。
fn fetch(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let (host, port, path) = split_https(url)?;

    let agent = to_wide(concat!("Barline/", env!("CARGO_PKG_VERSION")));
    // SAFETY: 三个 PCWSTR 都是空或本地 NUL 结尾缓冲。
    let session = Handle(unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err(String::from("下载失败：WinHttpOpen 失败"));
    }
    // SAFETY: session 有效；超时值是有限的毫秒数。
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 60_000);
    }

    let host_w = to_wide(&host);
    // SAFETY: host_w NUL 结尾；session 有效。
    let connect = Handle(unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0) });
    if connect.0.is_null() {
        return Err(format!("下载失败：连接 {host} 失败"));
    }

    let path_w = to_wide(&path);
    let verb = to_wide("GET");
    // SAFETY: 所有 PCWSTR 指向本地 NUL 结尾缓冲；connect 有效。
    let request = Handle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            core::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return Err(String::from("下载失败：WinHttpOpenRequest 失败"));
    }

    // SAFETY: request 有效；policy 是 u32 的小端字节，长度 4。
    let policy = winhttp_redirect_always();
    let policy_bytes = policy.to_le_bytes();
    let _ = unsafe {
        WinHttpSetOption(
            Some(request.0.cast_const()),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy_bytes),
        )
    };

    // SAFETY: request 有效；无请求体。
    unsafe {
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|e| format!("下载失败：发送请求失败（{e}）"))?;
        WinHttpReceiveResponse(request.0, core::ptr::null_mut())
            .map_err(|e| format!("下载失败：接收响应失败（{e}）"))?;
    }

    let status = query_status(request.0).unwrap_or(0);
    if status != 200 {
        return Err(format!("下载失败：HTTP {status}"));
    }

    let mut out: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let mut avail: u32 = 0;
        // SAFETY: avail 是本地变量；request 有效。
        unsafe {
            WinHttpQueryDataAvailable(request.0, &mut avail)
                .map_err(|e| format!("下载失败：读取大小失败（{e}）"))?;
        }
        if avail == 0 {
            break;
        }
        let want = (avail as usize).min(buf.len());
        let mut read: u32 = 0;
        // SAFETY: buf 至少 want 字节可写；read 是本地变量。
        unsafe {
            WinHttpReadData(request.0, buf.as_mut_ptr().cast(), want as u32, &mut read)
                .map_err(|e| format!("下载失败：读取数据失败（{e}）"))?;
        }
        if read == 0 {
            break;
        }
        out.extend_from_slice(&buf[..read as usize]);
        if out.len() > max_bytes {
            return Err(format!("下载失败：响应超过 {} 字节上限", max_bytes));
        }
    }
    Ok(out)
}

fn winhttp_redirect_always() -> u32 {
    // windows-rs 0.62 里这个常量就是 u32。
    WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS
}

fn query_status(request: *mut core::ffi::c_void) -> Option<u32> {
    let mut code: u32 = 0;
    let mut len: u32 = core::mem::size_of::<u32>() as u32;
    // SAFETY: code 是 u32，len 是它的字节数；request 有效。
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut code as *mut u32).cast()),
            &mut len,
            core::ptr::null_mut(),
        )
    };
    ok.ok().map(|_| code)
}

/// 拆 `https://host[:port]/path?query`。
fn split_https(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("下载失败：只接受 https 链接（{url}）"))?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(format!("下载失败：URL 缺少主机名（{url}）"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| format!("下载失败：端口非法（{url}）"))?,
        ),
        None => (authority.to_string(), 443),
    };
    if host.is_empty() {
        return Err(format!("下载失败：主机名为空（{url}）"));
    }
    Ok((host, port, path.to_string()))
}
