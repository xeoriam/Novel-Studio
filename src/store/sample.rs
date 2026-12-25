//! First-run sample project seeding.

use crate::store::project::{Project, list_projects};
use crate::store::types::*;
use anyhow::Result;
use std::path::Path;

pub fn ensure_sample_project(root: &Path) -> Result<Option<ProjectInfo>> {
    if !list_projects(root).is_empty() {
        return Ok(None);
    }
    let mut p = Project::create(
        root,
        "雾港来信",
        "示例项目：一座终年有雾的港口城市，失踪的灯塔守夜人留下七封信。",
        "中文",
        120_000,
    )?;
    let ch1 = p.add_chapter("雾港")?;
    let s1 = p.add_scene(&ch1.id, "抵达")?;
    p.write_scene_body(
        &s1.id,
        "zh",
        "雾从海面上漫过来的时候，林晚舟正站在防波堤的尽头。\n\n她数了数口袋里的船票——三张，日期分别是昨天、今天和明天。售票员说雾港的船只在雾散时靠岸，可这座城市的雾，已经三年没有散过了。\n\n远处，灯塔的光一明一灭，像某种缓慢的呼吸。",
    )?;
    p.write_scene_body(
        &s1.id,
        "en",
        "When the fog rolled in from the sea, Lin Wanzhou was standing at the end of the breakwater.\n\nShe counted the tickets in her pocket — three of them, dated yesterday, today, and tomorrow. The clerk had said the boats of Fog Harbor only dock when the fog lifts, but the fog over this city had not lifted in three years.",
    )?;
    let s2 = p.add_scene(&ch1.id, "第一封信")?;
    p.write_scene_body(
        &s2.id,
        "zh",
        "信是在灯塔的门缝里发现的。没有邮票，没有署名，只有一行字：\n\n「不要相信雾里的人，包括我。」\n\n林晚舟把信折好，望向雾的深处。那里似乎站着一个人影，一动不动。",
    )?;
    let ch2 = p.add_chapter("守夜人")?;
    let s3 = p.add_scene(&ch2.id, "旧档案")?;
    p.write_scene_body(
        &s3.id,
        "zh",
        "市政厅的档案室在地下二层。管理员说，灯塔守夜人的名册在三年前的大火里烧掉了。\n\n可林晚舟在灰烬的照片里，看到了一个熟悉的名字——她自己的名字，写在守夜人一栏，字迹是她父亲的。",
    )?;

    let mut lin = Character {
        name: "林晚舟".into(),
        aliases: "晚舟".into(),
        age: "27".into(),
        appearance: "短发，常穿深灰色风衣，左手腕有一道旧疤。".into(),
        personality: "冷静、执拗，不轻易相信任何人，包括自己。".into(),
        background: "前海事调查员，父亲曾是雾港灯塔守夜人，三年前失踪。".into(),
        identity: "主角 / 调查者".into(),
        goal: "找到父亲失踪的真相，弄清七封信的来源。".into(),
        strengths: "观察力强，熟悉港口与潮汐。".into(),
        weaknesses: "对雾有近乎偏执的恐惧与依赖。".into(),
        relationships: "与守夜人老陈亦师亦友；与船长沈雾关系暧昧。".into(),
        arc: "从只信证据，到学会相信雾里的人。".into(),
        status: "活跃".into(),
        ..Default::default()
    };
    p.save_character(&mut lin)?;
    let mut chen = Character {
        name: "老陈".into(),
        age: "63".into(),
        personality: "寡言，嗜酒，记性极好。".into(),
        background: "前灯塔副守夜人，大火唯一的幸存者。".into(),
        identity: "关键证人".into(),
        goal: "守住一个秘密，直到雾散。".into(),
        relationships: "林晚舟父亲的搭档。".into(),
        status: "活跃".into(),
        ..Default::default()
    };
    p.save_character(&mut chen)?;
    let mut shen = Character {
        name: "沈雾".into(),
        age: "31".into(),
        personality: "爽利，爱开玩笑，雾天从不出航。".into(),
        background: "雾港唯一的女船长，船只只在雾散时靠岸。".into(),
        identity: "船长".into(),
        goal: "等雾散的那一天，带所有人离开。".into(),
        relationships: "与林晚舟关系暧昧；与老陈是旧识。".into(),
        status: "活跃".into(),
        ..Default::default()
    };
    p.save_character(&mut shen)?;
    // structured relations so the relation graph has content on first run
    let _ = p.add_relation(&lin.id, &chen.id, "亦师亦友", "老陈是林父的搭档，暗中照看林晚舟");
    let _ = p.add_relation(&lin.id, &shen.id, "暧昧", "船长与调查者，雾散之约");
    let _ = p.add_relation(&chen.id, &shen.id, "旧识", "大火那夜沈雾的船就在港外");

    for (cat, title, body, status) in [
        (
            "Geography 地理",
            "雾港",
            "终年被海雾笼罩的港口城市。雾的浓度与潮汐同步，雾最浓时能见度不足三米。居民以雾钟报时。",
            "Confirmed",
        ),
        (
            "Rules 世界规则",
            "雾中人",
            "雾里会出现与真实人物完全相同的人影，称为「雾中人」。他们只说真话，但只说一半。",
            "Confirmed",
        ),
        (
            "Organizations 组织",
            "守夜人公会",
            "负责灯塔与雾钟的古老组织，成员名单不对外公开。三年前大火后名册遗失。",
            "Draft",
        ),
    ] {
        let mut e = WorldEntry {
            category: cat.into(),
            title: title.into(),
            body: body.into(),
            status: status.into(),
            ..Default::default()
        };
        p.save_world_entry(&mut e)?;
    }

    for (title, story_time, sort, desc, chars, loc) in [
        (
            "灯塔大火",
            "三年前 · 冬至夜",
            1.0,
            "灯塔档案室起火，守夜人名册烧毁，林父失踪。",
            "老陈",
            "灯塔档案室",
        ),
        (
            "林晚舟抵达雾港",
            "现在 · 第一天",
            2.0,
            "林晚舟持三张船票抵达，在灯塔门缝发现第一封信。",
            "林晚舟",
            "防波堤",
        ),
    ] {
        let mut e = TimelineEvent {
            title: title.into(),
            story_time: story_time.into(),
            story_sort: sort,
            description: desc.into(),
            characters: chars.into(),
            location: loc.into(),
            ..Default::default()
        };
        p.save_timeline_event(&mut e)?;
    }

    for (zh, en, category, note) in [
        ("林晚舟", "Lin Wanzhou", "人名", "主角姓名，拼音不加声调"),
        ("雾港", "Fog Harbor", "地名", "港口城市名，首字母大写"),
        (
            "灯塔",
            "lighthouse",
            "专名",
            "示例：部分场景英文未译，术语检查会报出",
        ),
    ] {
        let mut t = Term {
            zh: zh.into(),
            en: en.into(),
            category: category.into(),
            note: note.into(),
            ..Default::default()
        };
        p.save_term(&mut t)?;
    }

    // v0.5.0 sample deps + world links so the graphs have real content
    let _ = p.add_scene_dep(&s1.id, &s2.id, "前置", "抵达雾港后才在灯塔发现第一封信");
    let _ = p.add_scene_dep(&s2.id, &s3.id, "伏笔回收", "信的警告指向档案室名册");
    {
        let entries = p.world_entries();
        let find = |title: &str| entries.iter().find(|e| e.title == title).map(|e| e.id.clone());
        if let (Some(fog), Some(people), Some(guild)) =
            (find("雾港"), find("雾中人"), find("守夜人公会")) {
            let _ = p.add_world_link(&people, &fog, "栖居于", "雾中人只在雾港的雾里出现");
            let _ = p.add_world_link(&guild, &fog, "守护", "公会负责灯塔与雾钟");
        }
    }

    // scene metadata so Plot outline / statistics have real content (v0.4.0)
    for (mut sc, pov, loc, conflict, status) in [
        (s1, "林晚舟", "防波堤", "船只只在雾散时靠岸，雾已三年未散", "Draft"),
        (s2, "林晚舟", "灯塔", "信上说不要相信雾里的人", "Draft"),
        (s3, "林晚舟", "市政厅档案室", "名册里有自己的名字", "Outline"),
    ] {
        sc.pov = pov.into();
        sc.location = loc.into();
        sc.conflict = conflict.into();
        sc.status = status.into();
        let _ = p.update_scene_meta(&sc);
    }

    p.log_activity("示例项目已创建，可直接编辑或删除");
    let info = ProjectInfo {
        dir: p.dir.clone(),
        meta: p.meta.clone(),
    };
    Ok(Some(info))
}

#[cfg(test)]
mod tests {
    use super::*;
    
    
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("novel-studio-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sample_project_seeds_once() {
        let root = temp_root("sample");
        assert!(ensure_sample_project(&root).unwrap().is_some());
        assert!(ensure_sample_project(&root).unwrap().is_none());
        let infos = list_projects(&root);
        assert_eq!(infos.len(), 1);
        let p = Project::open(&infos[0].dir).unwrap();
        assert_eq!(p.chapters().len(), 2);
        assert_eq!(p.characters().len(), 3);
        assert_eq!(p.relations().len(), 3);
        assert!(p.stats().total_words > 100);
        let _ = std::fs::remove_dir_all(&root);
    }
}
