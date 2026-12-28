//! AUMID / 进程名 → 播放器显示名映射表（`ARCHITECTURE.md` §14.5 / R3 拍板）。
//!
//! 双路匹配：**AUMID 优先，进程名兜底**。两条路都是「小写子串包含」，
//! 因为不同播放器上报的 AUMID 形态差异很大：
//! - 打包应用是 `Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic`
//! - 传统 win32 常常就是 `CloudMusic.exe`
//! - 浏览器是 `Chrome` / `MSEdge` 这种裸名
//!
//! M1 只需要「显示名」；v1.1.16 起不再有网页回退（回退字段已删除）。

use std::collections::BTreeMap;

/// 一条播放器映射。
#[derive(Debug, Clone, Copy)]
pub struct PlayerInfo {
    /// 显示名（中文优先，与系统语言无关——这是播放器品牌名）
    pub display_name: &'static str,
    /// 进程名（小写，含 `.exe`）；未知时为空串
    pub process_name: &'static str,
}

/// 未知播放器。
pub const UNKNOWN: PlayerInfo = PlayerInfo {
    display_name: "未知播放器",
    process_name: "",
};

/// 静态映射表（31 条，覆盖国内主流 + 国际主流 + 浏览器）。
///
/// 字段顺序：`(aumid 关键字, 进程名关键字, PlayerInfo)`
pub const TABLE: &[(&str, &str, PlayerInfo)] = &[
    (
        "cloudmusic",
        "cloudmusic.exe",
        PlayerInfo {
            display_name: "网易云音乐",
            process_name: "cloudmusic.exe",
        },
    ),
    (
        "qqmusic",
        "qqmusic.exe",
        PlayerInfo {
            display_name: "QQ 音乐",
            process_name: "qqmusic.exe",
        },
    ),
    (
        "tencent.qqmusic",
        "qqmusic.exe",
        PlayerInfo {
            display_name: "QQ 音乐",
            process_name: "qqmusic.exe",
        },
    ),
    (
        // 2026-12-28（腾讯视频）：客户端进程名是 QQLive.exe，主播放不报 SMTC，
        // 走 WASAPI 兜底时靠进程名查这张表拿品牌名（实测）。
        "qqlive",
        "qqlive.exe",
        PlayerInfo {
            display_name: "腾讯视频",
            process_name: "qqlive.exe",
        },
    ),
    (
        // 2026-12-28 验收实测：腾讯视频主播放的音频会话不在 QQLive.exe 上，
        // 而在其子进程 TMPThumb.exe（产品名就是「腾讯视频」）；不登记就会显示成
        // 未知播放器。TMPThumbHD.exe 是同系列高清版本，一并登记。
        "tmpthumb",
        "tmpthumb.exe",
        PlayerInfo {
            display_name: "腾讯视频",
            process_name: "tmpthumb.exe",
        },
    ),
    (
        "tmpthumbhd",
        "tmpthumbhd.exe",
        PlayerInfo {
            display_name: "腾讯视频",
            process_name: "tmpthumbhd.exe",
        },
    ),
    (
        // 2026-12-28 验收实测：Steam 客户端的音频会话来自 steam.exe（及 webhelper）。
        "steam",
        "steam.exe",
        PlayerInfo {
            display_name: "Steam",
            process_name: "steam.exe",
        },
    ),
    (
        "steamwebhelper",
        "steamwebhelper.exe",
        PlayerInfo {
            display_name: "Steam",
            process_name: "steamwebhelper.exe",
        },
    ),
    (
        "spotify",
        "spotify.exe",
        PlayerInfo {
            display_name: "Spotify",
            process_name: "spotify.exe",
        },
    ),
    (
        // v1.1.17（问题 7）：实测汽水音乐的 SMTC AUMID 直接是**中文名「汽水音乐」**
        // （日志：aumid=汽水音乐，process 为空）——上面的英文键全部匹配不到，
        // 导致「未知播放器」+ pids=[]。进程名是 SodaMusic.exe（快照可查）。
        "汽水音乐",
        "sodamusic.exe",
        PlayerInfo {
            display_name: "汽水音乐",
            process_name: "sodamusic.exe",
        },
    ),
    (
        // v1.1.16（问题 6/7）：汽水音乐的真实进程名是 SodaMusic.exe（实测
        // D:\APP\汽水音乐\Soda Music\3.1.2\SodaMusic.exe，多进程），SMTC AUMID
        // 也不含 "qishui"——旧键匹配不到，导致「未知播放器」与音量/激活全部失联。
        "sodamusic",
        "sodamusic.exe",
        PlayerInfo {
            display_name: "汽水音乐",
            process_name: "sodamusic.exe",
        },
    ),
    (
        "qishui",
        "sodamusic.exe",
        PlayerInfo {
            display_name: "汽水音乐",
            process_name: "sodamusic.exe",
        },
    ),
    (
        "douyinmusic",
        "sodamusic.exe",
        PlayerInfo {
            display_name: "汽水音乐",
            process_name: "sodamusic.exe",
        },
    ),
    (
        "kugou",
        "kugou.exe",
        PlayerInfo {
            display_name: "酷狗音乐",
            process_name: "kugou.exe",
        },
    ),
    (
        "kuwo",
        "kwmusic.exe",
        PlayerInfo {
            display_name: "酷我音乐",
            process_name: "kwmusic.exe",
        },
    ),
    (
        "kuwomusic",
        "kuwomusic.exe",
        PlayerInfo {
            display_name: "酷我音乐",
            process_name: "kuwomusic.exe",
        },
    ),
    (
        // v2.2.0：LX Music（洛雪音乐助手，Electron）的 SMTC AUMID 是反向域名
        // `cn.toside.music.desktop`，而 process 为空（日志实测）——AUMID 与音频会话
        // 进程名 `lx-music-desktop.exe` 没有任何公共子串，旧表命中不了，表现为
        // 「未知播放器」。音量本身已由自动兜底接管，但**品牌名**只能来自这张表
        // （程序自身的版本信息只有 lx-music-desktop，没有中文/品牌名）。
        "cn.toside.music.desktop",
        "lx-music-desktop.exe",
        PlayerInfo {
            display_name: "LX Music",
            process_name: "lx-music-desktop.exe",
        },
    ),
    (
        // 兜底：某些版本 / 自定义打包只上报 `lx-music` 或带进程名后缀的形态。
        "lx-music",
        "lx-music-desktop.exe",
        PlayerInfo {
            display_name: "LX Music",
            process_name: "lx-music-desktop.exe",
        },
    ),
    (
        "foobar2000",
        "foobar2000.exe",
        PlayerInfo {
            display_name: "Foobar2000",
            process_name: "foobar2000.exe",
        },
    ),
    (
        "potplayer",
        "potplayermini64.exe",
        PlayerInfo {
            display_name: "PotPlayer",
            process_name: "potplayermini64.exe",
        },
    ),
    (
        "microsoft.zunemusic",
        "music.ui.exe",
        PlayerInfo {
            display_name: "媒体播放器",
            process_name: "music.ui.exe",
        },
    ),
    (
        "microsoft.zunevideo",
        "video.ui.exe",
        PlayerInfo {
            display_name: "电影和电视",
            process_name: "video.ui.exe",
        },
    ),
    (
        // 2026-12-28（腾讯视频实测）：WebView2 子进程的 AUMID/进程名就是
        // msedgewebview2.exe，它不是 Edge 浏览器，却会被下面的 "msedge" 子串
        // 命中而误报成 Edge（腾讯视频客户端内置网页的广告片段就是这种会话）。
        // 必须排在 Edge 条目之前拦下：显示名用运行时的真实产品名
        // 「Microsoft Edge WebView2」，进程身份保留真实的 msedgewebview2.exe。
        // 设置页检测列表 / WASAPI 兜底还会经 appname 先沿父进程找宿主
        // （如腾讯视频内的 WebView2 → 腾讯视频），这里只是没有宿主信息时的名字。
        "msedgewebview2",
        "msedgewebview2.exe",
        PlayerInfo {
            display_name: "Microsoft Edge WebView2",
            process_name: "msedgewebview2.exe",
        },
    ),
    (
        // Edge 的 SMTC AUMID 常常就是裸的 "MSEdge"，既不含 ".exe" 也不含 "microsoftedge"
        "msedge",
        "msedge.exe",
        PlayerInfo {
            display_name: "Edge",
            process_name: "msedge.exe",
        },
    ),
    (
        "microsoftedge",
        "msedge.exe",
        PlayerInfo {
            display_name: "Edge",
            process_name: "msedge.exe",
        },
    ),
    (
        "chrome",
        "chrome.exe",
        PlayerInfo {
            display_name: "Chrome",
            process_name: "chrome.exe",
        },
    ),
    (
        "firefox",
        "firefox.exe",
        PlayerInfo {
            display_name: "Firefox",
            process_name: "firefox.exe",
        },
    ),
    (
        "brave",
        "brave.exe",
        PlayerInfo {
            display_name: "Brave",
            process_name: "brave.exe",
        },
    ),
    (
        "vlc",
        "vlc.exe",
        PlayerInfo {
            display_name: "VLC",
            process_name: "vlc.exe",
        },
    ),
    (
        "aimp",
        "aimp.exe",
        PlayerInfo {
            display_name: "AIMP",
            process_name: "aimp.exe",
        },
    ),
    (
        "groove",
        "groove.exe",
        PlayerInfo {
            display_name: "Groove 音乐",
            process_name: "groove.exe",
        },
    ),
];

/// 解析 AUMID（可能为空串）。永不返回 `None`——未命中时返回 [`UNKNOWN`]。
pub fn resolve(aumid: &str) -> PlayerInfo {
    let lower = aumid.to_ascii_lowercase();
    if lower.is_empty() {
        return UNKNOWN;
    }
    for (aumid_key, process_key, info) in TABLE {
        if lower.contains(aumid_key) {
            return *info;
        }
        if !process_key.is_empty() && lower.contains(process_key) {
            return *info;
        }
    }
    UNKNOWN
}

/// 用进程名兜底匹配（WASAPI 通道只有进程名，没有 AUMID）。
pub fn resolve_by_process(process_name: &str) -> PlayerInfo {
    let lower = process_name.to_ascii_lowercase();
    if lower.is_empty() {
        return UNKNOWN;
    }
    for (_aumid_key, process_key, info) in TABLE {
        if !process_key.is_empty() && lower.contains(process_key) {
            return *info;
        }
    }
    UNKNOWN
}

/// 进程名 → 品牌显示名（**全等**匹配，大小写不敏感）。
///
/// 设置页名单行要把 `cloudmusic.exe` 显示成「网易云音乐」，这里就是唯一查表口。
/// 返回 `None` 表示静态表不认识——调用方应原样显示用户填的进程名，
/// 不能替换成「未知播放器」，否则用户认不出自己加的是哪条。
pub fn display_name_for_process(process_name: &str) -> Option<&'static str> {
    let lower = process_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    TABLE
        .iter()
        .find(|(_aumid_key, process_key, _info)| !process_key.is_empty() && lower == *process_key)
        .map(|(_aumid_key, _process_key, info)| info.display_name)
}

/// 「进程名（含 `.exe`）→ 品牌显示名」全表，一次性下发给设置页。
///
/// 静态表里同一个进程名可能出现在多条（汽水音乐 4 条、QQ 音乐 2 条），
/// 这里按进程名去重（BTreeMap 保证 JSON 输出稳定、测试可复现）。
pub fn display_names() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (_aumid_key, process_key, info) in TABLE {
        if process_key.is_empty() {
            continue;
        }
        out.entry(process_key.to_string())
            .or_insert_with(|| info.display_name.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_at_least_twenty_entries() {
        assert!(TABLE.len() >= 20, "映射表条目数 = {}", TABLE.len());
    }

    #[test]
    fn resolves_cloudmusic_aumid() {
        assert_eq!(resolve("CloudMusic.exe").display_name, "网易云音乐");
        assert_eq!(
            resolve("cloudmusic.exe").process_name,
            "cloudmusic.exe"
        );
    }

    #[test]
    fn resolves_packaged_app_aumid() {
        let p = resolve("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic");
        assert_eq!(p.display_name, "媒体播放器");
    }

    #[test]
    fn resolves_edge_and_chrome() {
        assert_eq!(resolve("MSEdge").display_name, "Edge");
        assert_eq!(resolve("Chrome").display_name, "Chrome");
    }

    #[test]
    fn unknown_falls_back_without_panic() {
        assert_eq!(resolve("SomeUnknownPlayer.exe").display_name, UNKNOWN.display_name);
        assert_eq!(resolve("").display_name, UNKNOWN.display_name);
        assert_eq!(resolve_by_process("").display_name, UNKNOWN.display_name);
    }

    #[test]
    fn process_name_path_matches() {
        assert_eq!(resolve_by_process("Spotify.exe").display_name, "Spotify");
    }

    /// **v2.2.0（LX Music）**：AUMID 是反向域名 `cn.toside.music.desktop`、SMTC
    /// 不给进程名，而音频会话进程是 `lx-music-desktop.exe`——两者没有公共子串，
    /// 旧表命中不了。这条锁住映射本身（音量自动兜底是另一条链，不依赖它）。
    #[test]
    fn resolves_lx_music_reverse_domain_aumid() {
        let p = resolve("cn.toside.music.desktop");
        assert_eq!(p.display_name, "LX Music");
        assert_eq!(p.process_name, "lx-music-desktop.exe");
        // 进程名兜底（WASAPI 通道 / 黑名单品牌名）
        assert_eq!(
            resolve_by_process("LX-Music-Desktop.exe").display_name,
            "LX Music"
        );
        assert_eq!(
            display_name_for_process("lx-music-desktop.exe"),
            Some("LX Music")
        );
        // 音量链路的真实判据：空 process + 反向域名 AUMID 也要能对上音频会话
        assert!(crate::media::session_matches(
            "lx-music-desktop.exe",
            "",
            "cn.toside.music.desktop"
        ));
    }

    /// 2026-12-28（腾讯视频）：QQLive.exe → 腾讯视频。
    #[test]
    fn resolves_tencent_video_qqlive() {
        let p = resolve("QQLive.exe");
        assert_eq!(p.display_name, "腾讯视频");
        assert_eq!(p.process_name, "qqlive.exe");
        assert_eq!(resolve("qqlive").display_name, "腾讯视频");
        assert_eq!(resolve_by_process("QQLive.exe").display_name, "腾讯视频");
        assert_eq!(display_name_for_process("qqlive.exe"), Some("腾讯视频"));
        assert_eq!(
            display_names().get("qqlive.exe").map(String::as_str),
            Some("腾讯视频")
        );
    }

    /// 2026-12-28：msedgewebview2.exe 是嵌入的 WebView2 子进程，不该被 "msedge"
    /// 子串命中成 Edge；显示其真实产品名 Microsoft Edge WebView2，Edge 本身与
    /// 音量匹配链路不受影响。
    #[test]
    fn msedgewebview2_is_not_misidentified_as_edge() {
        let p = resolve("msedgewebview2.exe");
        assert_ne!(p.display_name, "Edge");
        assert_eq!(p.display_name, "Microsoft Edge WebView2");
        assert_eq!(p.process_name, "msedgewebview2.exe");
        assert_eq!(
            resolve_by_process("msedgewebview2.exe").display_name,
            "Microsoft Edge WebView2"
        );
        assert_eq!(
            display_name_for_process("msedgewebview2.exe"),
            Some("Microsoft Edge WebView2")
        );
        // Edge 浏览器本体不受影响
        assert_eq!(resolve("MSEdge").display_name, "Edge");
        assert_eq!(resolve("msedge.exe").display_name, "Edge");
        // 音频会话侧仍需按原始 AUMID 认得出这个进程
        assert!(crate::media::session_matches(
            "msedgewebview2.exe",
            "",
            "msedgewebview2.exe"
        ));
    }

    /// 2026-12-28 验收：腾讯视频的音频会话进程是 TMPThumb.exe；
    /// Steam 的音频会话进程是 steam.exe / steamwebhelper.exe。
    #[test]
    fn resolves_tencent_video_helper_and_steam_processes() {
        for image in ["TMPThumb.exe", "TMPThumbHD.exe"] {
            assert_eq!(resolve_by_process(image).display_name, "腾讯视频", "{image}");
            assert_eq!(display_name_for_process(image), Some("腾讯视频"), "{image}");
        }
        assert_eq!(resolve_by_process("steam.exe").display_name, "Steam");
        assert_eq!(resolve_by_process("steamwebhelper.exe").display_name, "Steam");
        assert_eq!(display_name_for_process("steam.exe"), Some("Steam"));
        assert_eq!(display_name_for_process("steamwebhelper.exe"), Some("Steam"));
        let names = display_names();
        assert_eq!(names.get("tmpthumb.exe").map(String::as_str), Some("腾讯视频"));
        assert_eq!(names.get("tmpthumbhd.exe").map(String::as_str), Some("腾讯视频"));
        assert_eq!(names.get("steam.exe").map(String::as_str), Some("Steam"));
        assert_eq!(names.get("steamwebhelper.exe").map(String::as_str), Some("Steam"));
    }

    /// 设置页名单行显示品牌名：全等匹配、大小写不敏感，未知返回 None。
    #[test]
    fn display_name_for_process_is_exact_and_case_insensitive() {
        assert_eq!(display_name_for_process("cloudmusic.exe"), Some("网易云音乐"));
        assert_eq!(display_name_for_process("CloudMusic.Exe"), Some("网易云音乐"));
        assert_eq!(display_name_for_process("qqmusic.exe"), Some("QQ 音乐"));
        // 没有 .exe 的写法不该命中——归一化已经把用户输入补成 `.exe`
        assert_eq!(display_name_for_process("cloudmusic"), None);
        assert_eq!(display_name_for_process("zzz-test.exe"), None);
        assert_eq!(display_name_for_process(""), None);
        assert_eq!(display_name_for_process("  "), None);
    }

    /// 下发映射：按进程名去重（汽水音乐在表里有 4 条），且键都带 `.exe`。
    #[test]
    fn display_names_dedups_by_process_and_covers_major_players() {
        let map = display_names();
        assert_eq!(map.get("cloudmusic.exe").map(String::as_str), Some("网易云音乐"));
        assert_eq!(map.get("qqmusic.exe").map(String::as_str), Some("QQ 音乐"));
        assert_eq!(map.get("sodamusic.exe").map(String::as_str), Some("汽水音乐"));
        assert_eq!(map.get("spotify.exe").map(String::as_str), Some("Spotify"));
        assert_eq!(
            map.keys().filter(|k| k.as_str() == "sodamusic.exe").count(),
            1,
            "同一进程名只允许一条，否则页面映射取哪条全看顺序"
        );
        let unique: std::collections::BTreeSet<&str> = TABLE
            .iter()
            .map(|(_aumid_key, process_key, _info)| *process_key)
            .filter(|k| !k.is_empty())
            .collect();
        assert_eq!(map.len(), unique.len(), "映射条数必须等于去重后的进程名条数");
        assert!(
            map.keys().all(|k| k.ends_with(".exe")),
            "映射键必须是带 .exe 的归一化进程名"
        );
    }
}
