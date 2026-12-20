//! Localized demo documents exist only in temporary QA notebooks.
//! They are fixtures, never substitutions applied to user documents.
pub(super) struct Example {
    pub folder: &'static str,
    pub names: [&'static str; 4],
    pub page: &'static str,
    pub sticky: &'static str,
}

pub(super) fn example() -> Example {
    match crate::i18n::tag() {
        "ja" => Example {
            folder: "旅の記録",
            names: ["朝露.md", "読書リスト.md", "仕事メモ.md", "週末の日記.md"],
            page: r#"# 湖畔の一日
朝の光が湖面に揺れる。**カメラ** と一冊の *詩集* を持って、対岸まで歩いた。

## 持ち物
- [x] 充電したカメラ
- [ ] 予備の万年筆
- 小さな `消しゴム`

> [!TIP] 朝の光
> 東へ歩くと、木々の間から光が差し込んでくる。

```rust
fn main() {
    let time = "07:00"; // 出発
}
```

![朝もやと山](dawn.svg)
![湖畔の松林](pine.svg)
![夕焼け](dusk.svg)
![月夜の帆船](night.svg)
![見つからない画像](missing.png)
"#,
            sticky: "# 夕暮れの散歩\n**カメラ** を持って、天気も確認しよう。\n\n- [x] 電池を充電\n- [ ] 日の入りの時刻をメモ\n\n> [!TIP] 静かな場所\n> 湖の西側にベンチがある。\n",
        },
        "en" => Example {
            folder: "Trips",
            names: [
                "Morning dew.md",
                "Reading list.md",
                "Work notes.md",
                "Weekend.md",
            ],
            page: r#"# A day by the lake
A breeze swept the water. I packed my **camera** and a book of *poems* for the walk.

## In my bag
- [x] A fully charged camera
- [ ] A spare fountain pen
- A small `eraser`

> [!TIP] Morning light
> Head east along the shore to catch the sun through the pines.

```rust
fn main() {
    let time = "07:00"; // Set out
}
```

![Misty hills](dawn.svg)
![Pines by the lake](pine.svg)
![Last light](dusk.svg)
![Sailing home](night.svg)
![Missing photo](missing.png)
"#,
            sticky: "# Evening walk\nPack the **camera** and check the weather.\n\n- [x] Charge the battery\n- [ ] Look up the sunset time\n\n> [!TIP] Find a quiet spot\n> There is a bench on the west shore.\n",
        },
        _ => Example {
            folder: "旅行",
            names: ["白露.md", "一周阅读清单.md", "工作手记.md", "周末随笔.md"],
            page: r#"# 湖边的一天
早上七点，风轻轻掠过水面。带上 **相机** 和一册 *诗集*，散步到湖的另一边。

## 随身清单
- [x] 充好电的相机
- [ ] 多带一支钢笔
- 一块小小的 `橡皮`

> [!TIP] 清晨的光线
> 沿湖向东走一段，能看见树叶间漏下的光。

```rust
fn main() {
    let time = "07:00"; // 出发
}
```

![薄雾与远山](dawn.svg)
![湖岸松林](pine.svg)
![日落余晖](dusk.svg)
![月下归帆](night.svg)
![没有找到的图片](missing.png)
"#,
            sticky: "# 傍晚的散步\n带上 **相机**，出门前记得看看天气。\n\n- [x] 充好电池\n- [ ] 记下日落的时间\n\n> [!TIP] 选一个安静的角落\n> 湖的西边有一张长椅。\n",
        },
    }
}
