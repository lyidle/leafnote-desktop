//! Four deterministic, local SVG fixtures for the real Markdown image loader.
//! These are only linked by the visual test, never shipped with an application.
use std::{fmt::Write, fs, path::Path};

pub(super) fn library(folder: &Path) -> anyhow::Result<std::path::PathBuf> {
    let names = [
        "北岸步道",
        "暮色与灯塔",
        "城南旧街",
        "四季花历",
        "临水的木屋",
        "湖畔书店",
        "出发之前",
        "山茶花",
        "长桥的倒影",
        "雨天的路线",
        "云层之上",
        "林间的光斑",
        "远山",
        "潮汐表",
        "岸边的芦苇",
        "春日手帐",
        "旅行素描",
        "车窗外",
        "白色帆船",
        "蓝调时分",
        "秋日来信",
        "湖心小岛",
        "树影和风",
        "露营清单",
        "新月",
        "镜头笔记",
        "拍星星的夜晚",
        "山野的声音",
        "胶片相机",
        "构图练习",
        "随身画具",
        "观鸟小记",
        "水面波纹",
        "桥下的风",
        "石板路",
        "南风",
    ];
    for name in names {
        fs::write(folder.join(format!("{name}.md")), format!("# {name}\n"))?;
    }
    let path = folder.join("湖畔摄影手册.md");
    let mut book = String::from(concat!(
        "# 湖畔摄影手册\n",
        "天亮之前出发，沿着木栈道走到湖的东岸。\n\n",
        "## 随身清单\n",
        "- [x] 给相机和备用电池充电\n",
        "- [ ] 带上脚架和快门线\n",
        "- [ ] 备好一张空存储卡\n\n",
        "> [!TIP] 清晨的光线\n",
        "> 把太阳留在画面外，等雾气慢慢散开。\n",
        "> 水面平静时，可以拍到远山的倒影。\n\n",
        "> [!WARNING]\n",
        "> 木栈道清晨湿滑，架脚架时记得留出通道。\n\n",
    ));
    for n in 1..=900 {
        writeln!(
            book,
            "## 第 {n} 天 · {}\n清晨的光落在芦苇上，风吹过湖面。\n\n- [ ] 整理相片\n- [ ] 记录焦距、光圈与快门速度\n",
            names[n % names.len()]
        )?;
    }
    fs::write(&path, book)?;
    Ok(path)
}

/// The outer stripe and the adjacent fill must both be continuous. Scan
/// native pixels, independent of window position and display scale.
pub(super) fn check_callout(frame: &image::RgbaImage, colors: crate::domain::appearance::Paint) {
    let (width, height) = frame.dimensions();
    let pixel = |x, y| u32::from_be_bytes(frame.get_pixel(x, y).0) >> 8;
    for y in 0..height.saturating_sub(40) {
        for x in 0..width.saturating_sub(16) {
            if pixel(x, y) != colors.fg
                || pixel(x + 1, y) != colors.fg
                || pixel(x + 10, y) != colors.bg
                || pixel(x, y + 14) != colors.fg
            {
                continue;
            }
            let first = (0..y)
                .rev()
                .take_while(|&v| pixel(x, v) == colors.fg)
                .last()
                .unwrap_or(y);
            let last = (y..height)
                .take_while(|&v| pixel(x, v) == colors.fg)
                .last()
                .unwrap();
            assert!(last - first >= 45, "short stripe at {x},{y}");
            assert!(
                (first..=last).all(|v| pixel(x + 10, v) == colors.bg),
                "callout background gap"
            );
            assert!(
                (last + 1..(last + 8).min(height)).all(|v| pixel(x, v) != colors.fg),
                "split stripe"
            );
            eprintln!("continuous callout, {} pixels", last + 1 - first);
            return;
        }
    }
    panic!("no visible callout stripe");
}
pub(super) fn samples(folder: &Path) -> anyhow::Result<()> {
    for (name, colors, x, y) in [
        (
            "dawn",
            [
                "8AB1CA", "FFDDAD", "FFF1C6", "CE9D85", "718A99", "456979", "19404D", "4D8092",
            ],
            683,
            230,
        ),
        (
            "pine",
            [
                "80C7BC", "FFE8A9", "FFFBDF", "93BDA0", "518E7F", "226065", "0E3439", "428882",
            ],
            455,
            197,
        ),
        (
            "dusk",
            [
                "786893", "FFB078", "FFF6B8", "E28871", "975674", "604366", "251C3B", "AE5674",
            ],
            865,
            299,
        ),
        (
            "night",
            [
                "15244B", "9BA6D6", "F9EADD", "727EB3", "434C80", "313764", "111933", "253669",
            ],
            362,
            152,
        ),
    ] {
        let [sky, haze, sun, far, mid, near, ink, lake] = colors;
        let mut details = String::new();
        for k in 0..86 {
            let px = (k * 593 + 19) % 1200;
            let py = 402 + (k * k * 17 + 11 * k) % 285;
            let sum = ((py - 400) as f32 * 0.21 + 5.) as i32;
            let w = 8 + (k * 23 + 21) % sum;
            write!(
                &mut details,
                r##"<path d="M{px} {py}h{w}" stroke="#{haze}" stroke-width="2" opacity=".34"/>"##
            )?;
        }
        for k in 0..26 {
            let px = x - 54 + (k * 47 + 7) % 55;
            let py = 406 + k * 8;
            let w = 20 + (k * 57 + 12) % 76;
            write!(
                &mut details,
                r##"<path d="M{px} {py}h{w}" stroke="#{sun}" stroke-width="4" opacity=".5"/>"##
            )?;
        }
        if name == "night" {
            for k in 0..102 {
                let px = (k * 457 + 181) % 1200;
                let py = (k * 113 + k * k * 31) % 274;
                let r = if k % 8 == 0 { 2. } else { 0.86 };
                write!(
                    &mut details,
                    r##"<circle cx="{px}" cy="{py}" r="{r}" fill="#{sun}" opacity=".72"/>"##
                )?;
            }
        }
        for k in 0..50 {
            let a = k * 41 % 245;
            let px = if k % 2 == 0 { a } else { 1200 - a };
            let py = if k % 2 == 0 { 540 + a / 3 } else { 485 + a / 3 };
            let f = ((k * 179 + 31) % 130 + 42) as f32 / 100.;
            write!(
                &mut details,
                r##"<use xlink:href="#tree" transform="translate({px} {py}) scale({f})"/>"##
            )?;
        }
        let svg = format!(
            r##"<svg viewBox="0 0 1200 680" width="1200" height="680" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
<defs>
<linearGradient id="sky" x2="0" y2="1"><stop stop-color="#{sky}"/><stop offset="1" stop-color="#{haze}"/></linearGradient>
<linearGradient id="water" x2="0" y2=".95"><stop stop-color="#{haze}"/><stop offset="1" stop-color="#{lake}"/></linearGradient>
<g id="tree" fill="#{ink}"><path d="M-2 5v-32l-20 5 12-18-8 3 12-23-7 3L0-102 13-57l-7-3 12 23-8-3 12 18-20-5V5Z"/></g>
</defs>
<path fill="url(#sky)" d="M0 0h1200v400H0Z"/>
<circle cx="{x}" cy="{y}" r="87" fill="#{sun}" opacity=".23"/>
<circle cx="{x}" cy="{y}" r="64" fill="#{sun}"/>
<path fill="#{far}" opacity=".63" d="m0 233 75-28 102 22 49-11 102 55 84-4 104 36 60-17 57 7 102-33 34 5 181-69 90 47 115-65 45 47v213H0Z"/>
<path fill="#{mid}" opacity=".87" d="m0 246 64 49 53-10 45 4 54-15 49 7 69-18 161 80 66-14 51 13 47-19 38 5 40-12 60 15 77-27 51 2 93-41 130-42 52-5v190H0Z"/>
<path fill="#{near}" d="M0 271 Q114 331 186 324 T408 372 L610 403H0ZM1200 237 Q1093 256 992 341 T745 403H1200Z"/>
<path fill="url(#water)" d="M0 400h1200v280H0Z"/>
<path fill="#{near}" opacity=".26" d="M0 399H610L360 423 190 499 0 528ZM1200 399H755L1020 452 1200 534Z"/>
<path d="M413 183q12-3 20 7 7-14 22-15M484 152q8-1 12 4 7-8 15-7M510 195q10 0 16 6 6-11 18-11" fill="none" stroke="#{ink}" stroke-width="3.4" stroke-linecap="round"/>
{details}
<g transform="translate(752 503)"><path fill="#{ink}" d="M-44 0H56L43 12h-75Z M5-89h2V0H5Z"/><path fill="#{sun}" d="M2-84-33-4H2Z M10-63V-4H39Z"/><ellipse cy="18" rx="52" ry="2" fill="#{ink}" opacity=".32"/></g>
<path fill="#{ink}" d="M0 497q139 34 177 83l71 27 147 40 66 33H0ZM1200 449l-116 39-93 54-96 53-75 17-81 40-119 28h580Z"/>
</svg>"##
        );
        fs::write(folder.join(format!("{name}.svg")), svg)?;
    }
    Ok(())
}

pub(crate) fn tap(w: &mut gpui_kit::Window, cx: &mut gpui_kit::App, x: f32, y: f32) {
    use gpui_kit::*;
    let position = point(px(x), px(y));
    w.simulate_mouse_move(position, cx);
    w.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: Default::default(),
            click_count: 1,
        }),
        cx,
    );
}
