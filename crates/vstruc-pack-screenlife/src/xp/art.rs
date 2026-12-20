//! Optical sizes are chosen in desktop coordinates, never from camera zoom.
fn master(key: &str) -> &'static str {
    match key {
        "folder" => include_str!("../../assets/xp/qingchuan_2008/folder.svg"), // 文件夹
        "documents" => include_str!("../../assets/xp/qingchuan_2008/documents.svg"), // 我的文档
        "computer" => include_str!("../../assets/xp/qingchuan_2008/computer.svg"), // 我的电脑
        "bin" => include_str!("../../assets/xp/qingchuan_2008/bin.svg"),       // 回收站
        "browser" => include_str!("../../assets/xp/qingchuan_2008/browser.svg"), // Internet Explorer
        "qq" => include_str!("../../assets/xp/qingchuan_2008/qq.svg"),           // 腾讯QQ
        "player" => include_str!("../../assets/xp/qingchuan_2008/player.svg"),   // 影音播放器
        "word" => include_str!("../../assets/xp/qingchuan_2008/word.svg"),       // Word 文档
        "drive" => include_str!("../../assets/xp/qingchuan_2008/drive.svg"),     // 本地磁盘
        "cd" => include_str!("../../assets/xp/qingchuan_2008/cd.svg"),           // 光盘驱动器
        "usb" => include_str!("../../assets/xp/qingchuan_2008/usb.svg"),         // 可移动盘
        "photo" => include_str!("../../assets/xp/qingchuan_2008/photo.svg"),     // 图片文件
        "audio" => include_str!("../../assets/xp/qingchuan_2008/audio.svg"),     // 音频文件
        "video" => include_str!("../../assets/xp/qingchuan_2008/video.svg"),     // 视频文件
        "archive" => include_str!("../../assets/xp/qingchuan_2008/archive.svg"), // 压缩包
        "text" => include_str!("../../assets/xp/qingchuan_2008/text.svg"),       // 文本文件
        "unknown" => include_str!("../../assets/xp/qingchuan_2008/unknown.svg"), // 未知文件
        "network" => include_str!("../../assets/xp/qingchuan_2008/network.svg"), // 网络连接
        "sound" => include_str!("../../assets/xp/qingchuan_2008/sound.svg"),     // 音量
        "back" => include_str!("../../assets/xp/qingchuan_2008/back.svg"),       // 后退
        "forward" => include_str!("../../assets/xp/qingchuan_2008/forward.svg"), // 前进
        "up" => include_str!("../../assets/xp/qingchuan_2008/up.svg"),           // 向上一级
        "go" => include_str!("../../assets/xp/qingchuan_2008/go.svg"),           // 转到
        "home" => include_str!("../../assets/xp/qingchuan_2008/home.svg"),       // 主页
        "refresh" => include_str!("../../assets/xp/qingchuan_2008/refresh.svg"), // 刷新
        "search" => include_str!("../../assets/xp/qingchuan_2008/search.svg"),   // 搜索
        "mail" => include_str!("../../assets/xp/qingchuan_2008/mail.svg"),       // 电子邮件
        "camera" => include_str!("../../assets/xp/qingchuan_2008/camera.svg"),   // 视频聊天
        "voice" => include_str!("../../assets/xp/qingchuan_2008/voice.svg"),     // 语音聊天
        "send" => include_str!("../../assets/xp/qingchuan_2008/send.svg"),       // 发送文件
        "friend" => include_str!("../../assets/xp/qingchuan_2008/friend.svg"),   // 邀请好友
        "smile" => include_str!("../../assets/xp/qingchuan_2008/smile.svg"),     // 表情
        "cut" => include_str!("../../assets/xp/qingchuan_2008/cut.svg"),         // 屏幕截图
        "terminal" => include_str!("../../assets/xp/qingchuan_2008/terminal.svg"), // 命令提示符
        "close" => include_str!("../../assets/xp/qingchuan_2008/close.svg"),     // 关闭窗口
        "min" => include_str!("../../assets/xp/qingchuan_2008/min.svg"),         // 最小化
        "max" => include_str!("../../assets/xp/qingchuan_2008/max.svg"),         // 最大化
        "alert" => include_str!("../../assets/xp/qingchuan_2008/alert.svg"),     // 系统警告
        "power" => include_str!("../../assets/xp/qingchuan_2008/power.svg"),     // 关闭计算机
        "logout" => include_str!("../../assets/xp/qingchuan_2008/logout.svg"),   // 注销
        "show_desktop" => include_str!("../../assets/xp/qingchuan_2008/show_desktop.svg"), // 显示桌面
        "sogou" => include_str!("../../assets/xp/qingchuan_2008/sogou.svg"), // 搜狗输入法
        "start" => include_str!("../../assets/xp/qingchuan_2008/start.svg"), // 开始
        "shortcut" => include_str!("../../assets/xp/qingchuan_2008/shortcut.svg"), // 快捷方式角标
        _ => master("unknown"),
    }
}
pub(crate) fn icon(key: &str, size: f32) -> String {
    let mut svg = master(key).to_owned();
    for (threshold, group) in [(48., "engraving"), (22., "polish")] {
        if size < threshold {
            let start_tag = format!(r#"<g class="{group}">"#);
            while let Some(a) = svg.find(&start_tag) {
                let end = a + svg[a..].find("</g>").expect("bundled icon group") + 4;
                svg.replace_range(a..end, "");
            }
        }
    }
    if size < 22. {
        svg = svg.replace("stroke-width=\"1.5\"", "stroke-width=\"2.6\"");
    }
    svg
}
