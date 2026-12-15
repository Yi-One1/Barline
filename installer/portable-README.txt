曲栏 Barline v{{VERSION}}（x64 便携版）
=====================================

这是什么
--------
把媒体播控和歌词放进 Windows 任务栏的条带小组件。本包是便携版，解压即用，不写安装/卸载注册表项。

怎么用
------
1. 解压到任意可写目录（不要放 C:\Program Files，避免配置写不进去）。
2. 双击 barline.exe 启动；设置页需要 Microsoft Edge WebView2 Runtime（Win11 一般自带）。
3. 首次运行若被 SmartScreen 拦截：点「更多信息」→「仍要运行」。程序未做代码签名。

数据与配置
----------
- 默认都在 exe 同级：config.json、data\（barline.log、lyrics-cache、WebView2、lyrics）。
- 便携版不写卸载项；开机自启默认开启，会在 HKCU\Software\Microsoft\Windows\CurrentVersion\Run 写入一项，可在「设置 → 通用」关闭。
- 想换数据目录：设置 → 通用 → 数据目录。

更新
----
便携版不自动替换。到 https://github.com/Yi-One1/Barline/releases 下载新版 zip，退出旧版后覆盖 barline.exe 即可；config.json 与 data\ 会保留。

卸载
----
托盘菜单退出 → 删除整个文件夹；如果开过开机自启，先在设置里关闭。

许可证
------
MIT License，见同目录 LICENSE.txt。