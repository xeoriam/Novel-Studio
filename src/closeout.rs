//! v4.4.0 closeout registry: every known downgrade / unverified
//! item from V2-V4 graded in one place, with evidence and the next
//! step. `--closeout-report` prints it as Markdown; the doctor
//! summary carries the counts. Honest by construction: an item is
//! only "closed" with evidence, real-device items stay open until
//! the user reports them numbered (docs/V4-真机验收卡.md).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    /// Done, with evidence in the repo.
    Closed,
    /// Downgrade accepted as the product behaviour; documented.
    Accepted,
    /// Needs the user's real device / real tools to close.
    NeedsRealDevice,
    /// Deferred to a future version, with a stated trigger.
    Future,
    /// Explicitly not doing (user decision / licence / scope).
    NotDoing,
}

impl Grade {
    pub fn label(self) -> &'static str {
        match self {
            Grade::Closed => "已清仓",
            Grade::Accepted => "接受降级",
            Grade::NeedsRealDevice => "待真机",
            Grade::Future => "待后续版本",
            Grade::NotDoing => "不做",
        }
    }
}

pub struct Item {
    pub id: &'static str,
    pub title: &'static str,
    pub grade: Grade,
    pub evidence: &'static str,
    pub next: &'static str,
}

pub const ITEMS: &[Item] = &[
    Item {
        id: "C-01",
        title: "选区浮条跟随选区",
        grade: Grade::Closed,
        evidence: "v4.0 探针接通引擎几何 API，浮条锚定选区上方、贴顶翻下（REGRESSION v4.0 节）",
        next: "真机手感见验收卡 B 节",
    },
    Item {
        id: "C-02",
        title: "Ctrl+F 全匹配高亮 / 拖拽插入线 / Focus 当前段落变暗",
        grade: Grade::Closed,
        evidence: "v4.0 装饰层落地，editor_kernel 单测 6（REGRESSION v4.0 节）",
        next: "真机观感见验收卡 B 节",
    },
    Item {
        id: "C-03",
        title: "格式标记真隐形（字形占位）",
        grade: Grade::Accepted,
        evidence: "v4.0 标记弱化+加粗斜体真渲染；真隐形需布局层折叠，引擎未暴露（V4.0 指导）",
        next: "上游暴露布局折叠或自绘文本层时复评",
    },
    Item {
        id: "C-04",
        title: "逐字墨效为装饰近似（非逐字 alpha 动画）",
        grade: Grade::Accepted,
        evidence: "v4.0 550ms 回落装饰近似，组词期不触发（REGRESSION v4.0 节）",
        next: "真机观感见验收卡 B 节",
    },
    Item {
        id: "C-05",
        title: "编译真后台 / 检查真后台",
        grade: Grade::Closed,
        evidence: "检查 v2.0 真后台；编译 v4.2 worker 线程+状态栏取消（REGRESSION v4.2 节）",
        next: "大项目真机不卡 UI 见验收卡 D 节",
    },
    Item {
        id: "C-06",
        title: "项目画布引用为文字行（非几何连线）",
        grade: Grade::Accepted,
        evidence: "v4.1 六类同图+引用行呈现章节/出场/关系/标签（REGRESSION v4.1 节）",
        next: "真机反馈连线需求强时再做几何连线",
    },
    Item {
        id: "C-07",
        title: "案头收件系统级拖放文件 / AI 归位建议",
        grade: Grade::Future,
        evidence: "v4.1 文本输入/粘贴+本地规则建议，文件走既有 Research 导入（REGRESSION v4.1 节）",
        next: "GPUI 拖放事件探针后排期；AI 建议须确认才落数据",
    },
    Item {
        id: "C-08",
        title: "空格预览仅画布选中对象",
        grade: Grade::Future,
        evidence: "v4.1 书桌页画布空格预览（REGRESSION v4.1 节）",
        next: "真机用顺后扩到 Binder/卡片列表",
    },
    Item {
        id: "C-09",
        title: "MCP 可读写直写",
        grade: Grade::Future,
        evidence: "v4.2 只读+提议式写入先行，管道实测全通（REGRESSION v4.2 节）",
        next: "外部客户端真机实连用过后，逐工具放开直写并保留逐条撤销",
    },
    Item {
        id: "C-10",
        title: "圆盘菜单",
        grade: Grade::NotDoing,
        evidence: "v4.3 评估不落地：与右键全对象菜单收益重叠、成本约独立一版（V4.3 指导 §3）",
        next: "复评条件：右键找动作慢或触控/手写笔成主要输入",
    },
    Item {
        id: "C-11",
        title: "向导单输入逐题作答（非多字段表单）",
        grade: Grade::Accepted,
        evidence: "v4.3 访谈 10 题/雪花 6 步，草稿确认落档（REGRESSION v4.3 节）",
        next: "真机作答手感见验收卡 E 节",
    },
    Item {
        id: "C-12",
        title: "外部改动基线仅覆盖中英文正文",
        grade: Grade::Accepted,
        evidence: "v4.3 基线哈希 zh/en 正文，检测/认领不覆盖（REGRESSION v4.3 节）",
        next: "第三语言项目真机出现后扩基线范围",
    },
    Item {
        id: "C-13",
        title: "fcitx5 20 项 / IME 组词期各面板不抢焦点",
        grade: Grade::NeedsRealDevice,
        evidence: "逻辑层 is_composing 可观测、组词期让路已实现（REGRESSION 输入法节）",
        next: "验收卡 A 节编号回报后关闭",
    },
    Item {
        id: "C-14",
        title: "真实 Ollama / bge-m3 / 远程端点全流程",
        grade: Grade::NeedsRealDevice,
        evidence: "管线 mock 单测+scene/structure 纯逻辑单测覆盖（REGRESSION v3.2/v3.3 节）",
        next: "验收卡 I 节真模型编号回报后关闭",
    },
    Item {
        id: "C-15",
        title: "Restic 全流程 / Git 真实远程冲突",
        grade: Grade::NeedsRealDevice,
        evidence: "状态机与命令单测覆盖，本环境无 restic（REGRESSION v0.9.2 节）",
        next: "验收卡 I 节编号回报后关闭",
    },
    Item {
        id: "C-16",
        title: "读屏完整遍历 / 竖排 RTL",
        grade: Grade::Future,
        evidence: "GPUI 0.3 AccessKit 能力有限，键盘全流程+对比度已落地（ACCESSIBILITY.md）",
        next: "上游无障碍能力探针后定级；验收卡 G 节先定级回报",
    },
    Item {
        id: "C-17",
        title: "高 DPI / 200% 字号遮挡 / 三档纹理观感 / 音效听感",
        grade: Grade::NeedsRealDevice,
        evidence: "字号缩放 token 全覆盖、对比度审计 288 对、真实录音 9 切片（REGRESSION v3.0/v3.4 节）",
        next: "验收卡 G/H 节编号回报后关闭",
    },
    Item {
        id: "C-18",
        title: "AppImage 真产出",
        grade: Grade::Closed,
        evidence: "v4.4 appimagetool 实产并验证 --version（RELEASE-v4.4.0.md 记 SHA256）",
        next: "真机双击运行见验收卡 F 节",
    },
    Item {
        id: "C-19",
        title: "Flatpak 真构建运行",
        grade: Grade::NeedsRealDevice,
        evidence: "清单 packaging/org.novelstudio.NovelStudio.yml 随包，ci-checks 结构断言；本环境无 flatpak-builder 未构建（DISTRIBUTION.md）",
        next: "有 flatpak-builder 的机器按清单构建后编号回报",
    },
    Item {
        id: "C-20",
        title: "epubcheck 校验",
        grade: Grade::Closed,
        evidence: "v4.4 --export-sample-epub + CI epubcheck job 真校验；本机结构断言单测（V4.4 指导 §0）",
        next: "CI 红了先看 epubcheck 报告再改导出",
    },
    Item {
        id: "C-21",
        title: "fmt/clippy 全清零门禁",
        grade: Grade::Accepted,
        evidence: "v4.4 棘轮门禁：clippy 零 error、warnings/fmt diff 不超基线只许降（scripts/lint-gate.sh）",
        next: "基线逐版下降；全清零需独立格式化提交，用户裁决后做",
    },
    Item {
        id: "C-22",
        title: "截图真机基线入 CI",
        grade: Grade::NeedsRealDevice,
        evidence: "Xvfb+lavapipe 渲染与真机不同，无头截图不冒充基线（ci.yml 注释）",
        next: "验收卡 F 节真机截图确认后入仓作基线",
    },
    Item {
        id: "C-23",
        title: "英文正文 AI / SmartType 英文剧本 / 跨场景拖拽文本",
        grade: Grade::Future,
        evidence: "英文浮条 v4.0 已有（格式/批注），AI 仍中文专属（REGRESSION v4.0 节）",
        next: "英文写作真机需求出现后排期",
    },
    Item {
        id: "C-24",
        title: "音效内置低延迟引擎与声像",
        grade: Grade::Future,
        evidence: "系统播放器子进程+真实录音，无录音事件静音不合成（LICENSE-NOTICE）",
        next: "真机听感回报延迟明显时探针内置引擎",
    },
    Item {
        id: "C-25",
        title: "Windows/macOS 真机",
        grade: Grade::NotDoing,
        evidence: "Linux 优先到底为用户既有决定（V4 指导 §5 不做清单）",
        next: "用户推翻决定后另开大版本",
    },
    Item {
        id: "C-26",
        title: "字级 Diff 超 600 字降级对照 / 语义 RAG 生成前不阻塞",
        grade: Grade::Accepted,
        evidence: "v3.2/v3.3 降级明示，引用走词法检索（REGRESSION v3.2 节）",
        next: "真模型真机延迟数据回来后复评阈值",
    },
];

pub fn counts() -> Vec<(Grade, usize)> {
    [
        Grade::Closed,
        Grade::Accepted,
        Grade::NeedsRealDevice,
        Grade::Future,
        Grade::NotDoing,
    ]
    .into_iter()
    .map(|g| (g, ITEMS.iter().filter(|i| i.grade == g).count()))
    .collect()
}

pub fn summary_line() -> String {
    let parts: Vec<String> = counts()
        .into_iter()
        .map(|(g, n)| format!("{} {n}", g.label()))
        .collect();
    format!(
        "遗留清仓登记 {} 项（{}），明细 novel-studio --closeout-report",
        ITEMS.len(),
        parts.join(" / ")
    )
}

pub fn render_report() -> String {
    let mut s = String::from("# Novel Studio 遗留降级清仓登记（v4.4.0）\n\n");
    s.push_str(&format!("{}\n\n", summary_line()));
    s.push_str("| 编号 | 事项 | 定级 | 证据 | 下一步 |\n|---|---|---|---|---|\n");
    for i in ITEMS {
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            i.id,
            i.title,
            i.grade.label(),
            i.evidence,
            i.next
        ));
    }
    s.push_str(
        "\n待真机项关闭条件：用户按 docs/V4-真机验收卡.md 编号回报通过，\
         再改本表定级；未回报不关闭。\n",
    );
    s
}

/// `--closeout-report`: print the registry as Markdown.
pub fn run_closeout_report() -> i32 {
    print!("{}", render_report());
    0
}

/// `--export-sample-epub <path>`: build a small EPUB from a fixed
/// sample document so CI can run the real epubcheck against the
/// exact exporter output. Also structurally validated locally.
pub fn run_export_sample_epub(path: &str) -> i32 {
    use crate::export::formats::{build_epub, validate_epub};
    use crate::export::model::{Block, BookChapter, BookDoc, ExportOptions};
    let doc = BookDoc {
        title: "雾港来信（样例）".into(),
        description: "Novel Studio epubcheck 样例导出".into(),
        author: "Novel Studio".into(),
        language: "zh-CN".into(),
        chapters: vec![
            BookChapter {
                title: "第1章 雾港".into(),
                blocks: vec![
                    Block::Para("雾从海面上漫进来，灯塔的光一圈一圈扫过屋顶。".into()),
                    Block::Quote("信是三天前到的，邮戳却停在十年前。".into()),
                    Block::Footnote {
                        label: "1".into(),
                        text: "雾港为虚构地名。".into(),
                    },
                ],
            },
            BookChapter {
                title: "第2章 灯塔".into(),
                blocks: vec![
                    Block::SceneHeading("守塔人".into()),
                    Block::Para("她把信放进铁盒，决定天亮就出发。".into()),
                    Block::Separator(String::new()),
                    Block::Para("The foghorn sounded twice.".into()),
                ],
            },
        ],
        ..Default::default()
    };
    let bytes = build_epub(&doc, &ExportOptions::default(), None);
    match validate_epub(&bytes) {
        Ok(note) => println!("结构校验通过：{note}"),
        Err(e) => {
            eprintln!("结构校验失败：{e:#}");
            return 1;
        }
    }
    match std::fs::write(path, &bytes) {
        Ok(()) => {
            println!("已写出样例 EPUB：{path}（{} 字节）", bytes.len());
            0
        }
        Err(e) => {
            eprintln!("写出失败：{e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_complete_and_graded() {
        assert!(ITEMS.len() >= 20);
        let mut ids: Vec<&str> = ITEMS.iter().map(|i| i.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ITEMS.len(), "编号不得重复");
        for i in ITEMS {
            assert!(!i.title.is_empty() && !i.evidence.is_empty() && !i.next.is_empty());
        }
        let total: usize = counts().into_iter().map(|(_, n)| n).sum();
        assert_eq!(total, ITEMS.len());
        let report = render_report();
        assert!(report.contains("待真机") && report.contains("C-01"));
    }

    #[test]
    fn sample_epub_builds_and_validates() {
        let dir = std::env::temp_dir().join("novel-studio-closeout-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.epub");
        assert_eq!(run_export_sample_epub(path.to_str().unwrap()), 0);
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"PK"));
        assert!(crate::export::formats::validate_epub(&bytes).is_ok());
        let book = crate::export::formats::parse_epub(&bytes, "x").unwrap();
        assert_eq!(book.chapters.len(), 2);
    }
}
