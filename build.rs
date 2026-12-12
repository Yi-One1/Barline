//! 构建脚本：
//! 1. 用 [`icon_geom`] 的**同一份几何**生成 `assets/icon.ico`（深色字形）与
//!    `assets/icon_light.ico`（浅色字形）。这样 exe 资源、托盘、设置窗口标题栏
//!    与小组件里的双音符不可能画成两个样——用户对图标的核心要求就是「到处一致」。
//! 2. 把 `assets/barline.rc`（图标 + manifest）编译成可链接的 `.lib`。
//!
//! `embed-resource` 在 `*-pc-windows-msvc` 下会自己去找 Windows SDK 里的 `rc.exe`
//! （见 `embed_resource::windows_msvc::find_windows_sdk_tool_impl`），找不到时才退回
//! `PATH` 里的 `rc.exe`。若两者都不可用，可设置环境变量 `RC` 显式指定路径。

// 用 `#[path]` 把同一份几何当模块编译：`icon_geom.rs` 开头是 `//!` 模块文档，
// 而 `include!` 展开出来的内部文档注释不被接受（只能在模块体最前面）。
// `#[path]` 走的是正常模块解析，`//!` 合法，且不需要复制任何几何。
#[path = "src/render/icon_geom.rs"]
#[allow(dead_code)] // 该模块有一部分 API 只给运行时（src/render/icon.rs）用
mod icon_geom;

/// 每像素每轴超采样数。6×6 = 36 个样本，覆盖 37 级灰度，肉眼无锯齿。
const SUPERSAMPLE: u32 = 6;

fn main() {
    println!("cargo:rerun-if-changed=assets/barline.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    // 几何改动必须重新生成 ICO；生成的 ico 本身**不**作为 rerun 输入
    // （否则 build.rs 写文件 → mtime 变化 → 无限重建）。
    println!("cargo:rerun-if-changed=src/render/icon_geom.rs");
    println!("cargo:rerun-if-env-changed=BARLINE_ICON_PREVIEW_DIR");

    // 白底 + 彩虹渐变之后，深色/浅色两档字形已经是同一张图；
    // 仍然分别写两份，是为了不改托盘 / 标题栏按明暗选资源 ID 的既有逻辑。
    let ico = icon_geom::ico_bytes(&icon_geom::ICO_SIZES, SUPERSAMPLE);
    write_if_changed("assets/icon.ico", &ico);
    write_if_changed("assets/icon_light.ico", &ico);

    // 验收用预览页：设了 BARLINE_ICON_PREVIEW_DIR 才生成，不影响日常构建。
    if let Ok(dir) = std::env::var("BARLINE_ICON_PREVIEW_DIR") {
        write_preview_page(&dir);
    }

    // 返回值是 CompilationResult，失败会在内部 panic，这里显式忽略避免 unused_must_use。
    let _ = embed_resource::compile("assets/barline.rc", embed_resource::NONE);
}

/// 生成一个可直接用浏览器打开的多尺寸预览页（仅验收时用）。
///
/// 每个尺寸单独产出一个单帧 ICO，页面里按原生尺寸 + 8 倍放大各展示一遍，
/// 并在浅色 / 深色两种背景上对照，避免「小尺寸糊了」只能在任务栏上碰运气。
fn write_preview_page(dir: &str) {
    let dir = std::path::Path::new(dir);
    if let Err(e) = std::fs::create_dir_all(dir) {
        println!("cargo:warning=创建预览目录 {dir:?} 失败：{e}");
        return;
    }
    let sizes = [16u32, 20, 24, 32, 48, 64, 128];
    for &sz in &sizes {
        let bytes = icon_geom::ico_bytes(&[sz], SUPERSAMPLE);
        if let Err(e) = std::fs::write(dir.join(format!("icon{sz}.ico")), bytes) {
            println!("cargo:warning=写预览 icon{sz}.ico 失败：{e}");
            return;
        }
    }

    let mut rows = String::new();
    for (class, label) in [("light", "浅色背景"), ("dark", "深色背景")] {
        rows.push_str(&format!(
            "<section><h2>{label}</h2><div class=\"row {class}\">"
        ));
        for &sz in &sizes {
            rows.push_str(&format!(
                "<div class=\"item\"><img src=\"icon{sz}.ico\" width=\"{sz}\" height=\"{sz}\"><div>{sz}px</div></div>"
            ));
        }
        rows.push_str("<div class=\"item\"><img class=\"zoom\" src=\"icon32.ico\" width=\"256\" height=\"256\"><div>32px × 8</div></div>");
        rows.push_str("</div></section>");
    }

    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>曲栏图标预览</title>\
<style>body{{font-family:\"Segoe UI Variable Text\",\"Segoe UI\",\"Microsoft YaHei UI\",system-ui,sans-serif;margin:24px;color:#111827;background:#fff}}\
h2{{font-size:14px;margin:20px 0 8px}}\
.row{{display:flex;flex-wrap:wrap;gap:20px;align-items:flex-end;padding:16px;border-radius:10px}}\
.row.light{{background:#f3f4f6;border:1px solid #e5e7eb}}\
.row.dark{{background:#1f2937;color:#e5e7eb}}\
.item{{text-align:center;font-size:11px;line-height:1.4}}\
.zoom{{image-rendering:pixelated}}\
</style>{rows}"
    );
    match std::fs::write(dir.join("preview.html"), html) {
        Ok(()) => println!("cargo:warning=图标预览已生成：{dir:?}\\preview.html"),
        Err(e) => println!("cargo:warning=写 preview.html 失败：{e}"),
    }
}

/// 内容有变化才写盘：避免每次构建都刷新 mtime（会让 git status 永远脏）。
fn write_if_changed(path: &str, bytes: &[u8]) {
    if let Ok(old) = std::fs::read(path) {
        if old == bytes {
            return;
        }
    }
    if let Err(e) = std::fs::write(path, bytes) {
        panic!("写入 {path} 失败：{e}");
    }
    println!("cargo:warning=已重新生成 {path}（{} 字节）", bytes.len());
}
