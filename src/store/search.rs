//! Full-text / lexical search, entity references, knowledge inventory
//! and the embedding index storage used by vector RAG.

use crate::ai::rag::*;
use crate::store::project::Project;
use crate::store::types::*;
use crate::store::util::*;
use anyhow::Result;
use rusqlite::params;

impl Project {
    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                for lang in ["zh", "en"] {
                    let body = self.read_scene_body(&sc.id, lang);
                    if let Some(pos) = body.find(q) {
                        let start = body[..pos]
                            .char_indices()
                            .rev()
                            .nth(18)
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        let end = body[pos..]
                            .char_indices()
                            .nth(40)
                            .map(|(i, _)| pos + i)
                            .unwrap_or(body.len());
                        hits.push(SearchHit {
                            kind: "scene".into(),
                            id: sc.id.clone(),
                            chapter_id: ch.id.clone(),
                            title: format!("{} / {}", ch.title, sc.title),
                            snippet: body[start..end].replace('\n', " "),
                        });
                        break;
                    }
                }
            }
        }
        for c in self.characters() {
            let hay = format!(
                "{} {} {} {} {}",
                c.name, c.aliases, c.personality, c.background, c.goal
            );
            if hay.contains(q) {
                hits.push(SearchHit {
                    kind: "character".into(),
                    id: c.id.clone(),
                    chapter_id: String::new(),
                    title: c.name.clone(),
                    snippet: c.personality.chars().take(60).collect(),
                });
            }
        }
        for e in self.world_entries() {
            if e.title.contains(q) || e.body.contains(q) || e.tags.contains(q) {
                hits.push(SearchHit {
                    kind: "world".into(),
                    id: e.id.clone(),
                    chapter_id: String::new(),
                    title: format!("{} / {}", e.category, e.title),
                    snippet: e
                        .body
                        .chars()
                        .take(60)
                        .collect::<String>()
                        .replace('\n', " "),
                });
            }
        }
        hits
    }
}

impl Project {
    pub fn scene_entity_refs(&self, scene_id: &str) -> Vec<EntityRef> {
        let body = self.read_scene_body(scene_id, "zh");
        let at = extract_mentions(&body, '@');
        let hash = extract_mentions(&body, '#');
        let mut out = Vec::new();
        for c in self.characters() {
            let mut names = vec![c.name.clone()];
            names.extend(split_names(&c.aliases));
            let count: usize = count_occurrences(&body, &c.name)
                + split_names(&c.aliases).iter()
                    .map(|a| count_alias_occurrences(&body, &c.name, a)).sum::<usize>();
            let explicit = at.iter().filter(|m| names.contains(m)).count();
            if count > 0 || explicit > 0 {
                out.push(EntityRef { kind: "character".into(), id: c.id.clone(),
                    name: c.name.clone(), count, explicit });
            }
        }
        for e in self.world_entries() {
            let aliases = split_names(&self.world_ext(&e.id).aliases);
            let count = count_occurrences(&body, &e.title)
                + aliases.iter().map(|a| count_alias_occurrences(&body, &e.title, a))
                    .sum::<usize>();
            let explicit = hash.iter()
                .filter(|m| *m == &e.title || aliases.contains(m)).count();
            if count > 0 || explicit > 0 {
                // Geography entries double as place entities (v0.4.0).
                let kind = if e.category.contains("Geography") || e.category.contains("地理") {
                    "location"
                } else { "world" };
                out.push(EntityRef { kind: kind.into(), id: e.id.clone(),
                    name: e.title.clone(), count, explicit });
            }
        }
        // Timeline event titles mentioned in the body (v0.4.0).
        for e in self.timeline_events() {
            if e.title.trim().chars().count() < 2 { continue; }
            let count = count_occurrences(&body, &e.title);
            let explicit = hash.iter().filter(|m| *m == &e.title).count();
            if count > 0 || explicit > 0 {
                out.push(EntityRef { kind: "event".into(), id: e.id.clone(),
                    name: e.title.clone(), count, explicit });
            }
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.count));
        out
    }

    // ---- lexical retrieval with citations (v0.3.0, not vector RAG) ----

    pub fn lexical_search(&self, query: &str, limit: usize) -> Vec<Citation> {
        self.lexical_search_scoped(query, limit, &SearchScope::whole())
    }

    /// Project alias pairs for synonym expansion (v0.7.0): glossary
    /// zh↔en and character name↔each alias.
    pub fn query_aliases(&self) -> Vec<(String, String)> {
        let mut pairs: Vec<(String, String)> = self
            .terms()
            .into_iter()
            .map(|t| (t.zh, t.en))
            .collect();
        for c in self.characters() {
            for alias in split_names(&c.aliases) {
                pairs.push((c.name.clone(), alias));
            }
        }
        pairs
    }

    /// Human-readable synonym/alias expansions a query would trigger
    /// (shown in the UI so expansion is never invisible).
    pub fn synonym_expansions(&self, query: &str) -> Vec<String> {
        crate::ai::synonyms::expand_query(query, &self.query_aliases()).1
    }

    /// Lexical retrieval restricted by the AI context selector (v0.4.0).
    /// Query tokens are synonym/alias-expanded at lower weight (v0.7.0,
    /// see `crate::ai::synonyms` for the stated scope).
    pub fn lexical_search_scoped(&self, query: &str, limit: usize, scope: &SearchScope) -> Vec<Citation> {
        let (qtokens, _notes) =
            crate::ai::synonyms::expand_query(query, &self.query_aliases());
        if qtokens.is_empty() { return Vec::new(); }
        // (kind, id, chapter_id, title, text)
        let mut docs: Vec<(String, String, String, String, String)> = Vec::new();
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                for lang in ["zh", "en"] {
                    let body = self.read_scene_body(&sc.id, lang);
                    if !body.trim().is_empty() {
                        docs.push(("scene".into(), sc.id.clone(), ch.id.clone(),
                            format!("{} / {}（{}）", ch.title, sc.title, lang),
                            format!("{} {} {}", sc.title, sc.title, body)));
                    }
                }
            }
        }
        for c in self.characters() {
            docs.push(("character".into(), c.id.clone(), String::new(),
                format!("人物 · {}", c.name),
                format!("{0} {0} {1} {2} {3} {4} {5}", c.name, c.aliases, c.identity, c.personality, c.background, c.goal)));
        }
        for e in self.world_entries() {
            docs.push(("world".into(), e.id.clone(), String::new(),
                format!("设定 · {} / {}", e.category, e.title),
                format!("{0} {0} {1} {2}", e.title, e.tags, e.body)));
        }
        for e in self.timeline_events() {
            docs.push(("timeline".into(), e.id.clone(), String::new(),
                format!("事件 · {}", e.title),
                format!("{0} {0} {1} {2} {3}", e.title, e.story_time, e.characters, e.description)));
        }
        for t in self.terms() {
            docs.push(("term".into(), t.id.clone(), String::new(),
                format!("术语 · {} → {}", t.zh, t.en),
                format!("{} {} {} {}", t.zh, t.en, t.category, t.note)));
        }
        // v0.9.2 R-04: Research joins RAG context when the scope
        // allows it (whole project or explicit include_research).
        for (id, title, text) in self.research_documents() {
            docs.push(("research".into(), id, String::new(), title, text));
        }
        docs.retain(|d| scope.allows(&d.0, &d.1));
        if docs.is_empty() { return Vec::new(); }
        let doc_tokens: Vec<Vec<String>> = docs.iter().map(|d| tokenize(&d.4)).collect();
        let n = docs.len() as f64;
        let avg_len = doc_tokens.iter().map(|t| t.len() as f64).sum::<f64>() / n;
        let (k1, b) = (1.2f64, 0.75f64);
        let mut scored: Vec<Citation> = Vec::new();
        for (i, doc) in docs.iter().enumerate() {
            let toks = &doc_tokens[i];
            let mut score = 0.0;
            for q in &qtokens {
                let tf = toks.iter().filter(|t| *t == &q.token).count() as f64;
                if tf == 0.0 { continue; }
                let df = doc_tokens.iter().filter(|t| t.contains(&q.token)).count() as f64;
                let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
                let norm = 1.0 - b + b * (toks.len() as f64 / avg_len.max(1.0));
                score += q.weight * idf * (tf * (k1 + 1.0)) / (tf + k1 * norm);
            }
            if score > 0.0 {
                // snippet around first literal query / token hit
                let text = &doc.4;
                let pos = text.find(query.trim())
                    .or_else(|| qtokens.iter()
                        .filter_map(|q| text.to_lowercase().find(&q.token)).min())
                    .unwrap_or(0);
                let start = text[..pos].char_indices().rev().nth(24).map(|(i, _)| i).unwrap_or(0);
                let end = text[pos..].char_indices().nth(70).map(|(i, _)| pos + i).unwrap_or(text.len());
                scored.push(Citation { kind: doc.0.clone(), id: doc.1.clone(),
                    chapter_id: doc.2.clone(), title: doc.3.clone(),
                    snippet: text[start..end].replace('\n', " "), score });
            }
        }
        scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(limit);
        scored
    }

    // ---- DOCX export (v0.3.0, hand-written OOXML, stored zip) ----
}

impl Project {
    /// Document inventory for the Knowledge page: real counts, no fake vectors.
    pub fn knowledge_inventory(&self) -> Vec<(String, usize, usize)> {
        // (source, documents, chunks) — chunk = ~800 chars paragraph block estimate
        let mut rows = Vec::new();
        let mut docs = 0;
        let mut chunks = 0;
        for sc in self.all_scenes() {
            for lang in ["zh", "en"] {
                let body = self.read_scene_body(&sc.id, lang);
                if !body.trim().is_empty() {
                    docs += 1;
                    chunks += chunk_count(&body);
                }
            }
        }
        rows.push(("小说正文 Manuscript".into(), docs, chunks));
        let chars = self.characters();
        rows.push((
            "人物档案 Characters".into(),
            chars.len(),
            chars.iter().map(|c| chunk_count(&c.background)).sum(),
        ));
        let world = self.world_entries();
        rows.push((
            "世界观 Worldbuilding".into(),
            world.len(),
            world.iter().map(|e| chunk_count(&e.body)).sum(),
        ));
        let events = self.timeline_events();
        rows.push(("时间线 Timeline".into(), events.len(), events.len()));
        let terms = self.terms();
        rows.push(("术语表 Glossary".into(), terms.len(), terms.len()));
        let research = self.research_items();
        rows.push(("Research 研究资料".into(), research.len(),
            research.iter().map(|i| chunk_count(&i.body)).sum()));
        rows
    }
}

impl Project {
    /// All embeddable documents, chunked at ~800 chars on paragraph
    /// boundaries. Same sources as lexical retrieval.
    pub fn embed_documents(&self) -> Vec<EmbedDoc> {
        let mut docs = Vec::new();
        let mut push = |kind: &str, id: &str, chapter_id: &str, title: String, text: String| {
            let chunks = chunk_text(&text, 800);
            for (i, chunk) in chunks.into_iter().enumerate() {
                if chunk.trim().is_empty() { continue; }
                docs.push(EmbedDoc {
                    doc_key: format!("{kind}:{id}:{i}"),
                    kind: kind.into(), entity_id: id.into(),
                    chapter_id: chapter_id.into(),
                    title: if i == 0 { title.clone() } else { format!("{title}（续{i}）") },
                    content_hash: content_hash(&chunk),
                    content: chunk,
                });
            }
        };
        for ch in self.chapters() {
            for sc in self.scenes(&ch.id) {
                for lang in ["zh", "en"] {
                    let body = self.read_scene_body(&sc.id, lang);
                    if !body.trim().is_empty() {
                        push("scene", &sc.id, &ch.id,
                            format!("{} / {}（{}）", ch.title, sc.title, lang),
                            format!("{}\n{}", sc.title, body));
                    }
                }
            }
        }
        for c in self.characters() {
            push("character", &c.id, "", format!("人物 · {}", c.name),
                format!("{} {} {} {} {} {}", c.name, c.aliases, c.identity,
                        c.personality, c.background, c.goal));
        }
        for e in self.world_entries() {
            push("world", &e.id, "", format!("设定 · {} / {}", e.category, e.title),
                format!("{} {} {}", e.title, e.tags, e.body));
        }
        for e in self.timeline_events() {
            push("timeline", &e.id, "", format!("事件 · {}", e.title),
                format!("{} {} {} {}", e.title, e.story_time, e.characters, e.description));
        }
        for t in self.terms() {
            push("term", &t.id, "", format!("术语 · {} → {}", t.zh, t.en),
                format!("{} {} {} {}", t.zh, t.en, t.category, t.note));
        }
        for (id, title, text) in self.research_documents() {
            push("research", &id, "", title, text);
        }
        docs
    }

    /// (indexed chunks for this model, total chunks, stale/new chunks)
    pub fn embedding_status(&self, model: &str) -> (usize, usize, usize) {
        let docs = self.embed_documents();
        let mut indexed = 0usize;
        let mut stale = 0usize;
        for d in &docs {
            let row: Option<(String, String)> = self.conn.query_row(
                "SELECT content_hash, model FROM embeddings WHERE doc_key=?1",
                params![d.doc_key], |r| Ok((r.get(0)?, r.get(1)?))).ok();
            match row {
                Some((hash, m)) if hash == d.content_hash && m == model => indexed += 1,
                _ => stale += 1,
            }
        }
        (indexed, docs.len(), stale)
    }

    /// Full live index detail for the RAG panel (v0.7.0): counts,
    /// vector dimension and last embedding time for `model`.
    pub fn embedding_detail(&self, model: &str) -> EmbeddingDetail {
        let (indexed, total, stale) = self.embedding_status(model);
        let (dim, last) = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(dim),0), COALESCE(MAX(updated_at),0) \
                 FROM embeddings WHERE model=?1",
                params![model],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .unwrap_or((0, 0));
        EmbeddingDetail { indexed, total, stale, dim, last_updated_at: last }
    }

    /// Persist the last index-build state (survives restart; the table
    /// is created IF NOT EXISTS on project open, old projects migrate).
    pub fn save_index_state(&mut self, state: &IndexStateInfo) -> Result<()> {
        self.ensure_writable("保存索引状态")?;
        self.conn.execute(
            "INSERT INTO index_state(id,model,dim,indexed,total,stale,last_run_at,last_status) \
             VALUES(1,?1,?2,?3,?4,?5,?6,?7) \
             ON CONFLICT(id) DO UPDATE SET model=?1,dim=?2,indexed=?3,total=?4,\
             stale=?5,last_run_at=?6,last_status=?7",
            params![
                state.model, state.dim, state.indexed, state.total, state.stale,
                state.last_run_at, state.last_status
            ],
        )?;
        Ok(())
    }

    pub fn index_state(&self) -> Option<IndexStateInfo> {
        self.conn
            .query_row(
                "SELECT model,dim,indexed,total,stale,last_run_at,last_status \
                 FROM index_state WHERE id=1",
                [],
                |r| {
                    Ok(IndexStateInfo {
                        model: r.get(0)?,
                        dim: r.get(1)?,
                        indexed: r.get(2)?,
                        total: r.get(3)?,
                        stale: r.get(4)?,
                        last_run_at: r.get(5)?,
                        last_status: r.get(6)?,
                    })
                },
            )
            .ok()
    }

    /// Documents whose stored vector is missing, from another model,
    /// or whose content hash changed — the incremental index work list.
    pub fn stale_embed_documents(&self, model: &str) -> Vec<EmbedDoc> {
        self.embed_documents().into_iter().filter(|d| {
            let row: Option<(String, String)> = self.conn.query_row(
                "SELECT content_hash, model FROM embeddings WHERE doc_key=?1",
                params![d.doc_key], |r| Ok((r.get(0)?, r.get(1)?))).ok();
            !matches!(row, Some((hash, m)) if hash == d.content_hash && m == model)
        }).collect()
    }

    pub fn upsert_embedding(&mut self, doc: &EmbedDoc, model: &str, vector: &[f32]) -> Result<()> {
        self.ensure_writable("写入向量索引")?;
        anyhow::ensure!(!vector.is_empty(), "向量为空，拒绝写入索引");
        self.conn.execute(
            "INSERT INTO embeddings(doc_key,kind,entity_id,chapter_id,title,content,content_hash,model,dim,vector,updated_at) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) \
             ON CONFLICT(doc_key) DO UPDATE SET kind=?2,entity_id=?3,chapter_id=?4,title=?5,content=?6,content_hash=?7,model=?8,dim=?9,vector=?10,updated_at=?11",
            params![doc.doc_key, doc.kind, doc.entity_id, doc.chapter_id, doc.title,
                    doc.content, doc.content_hash, model, vector.len() as i64,
                    vec_to_blob(vector), now_secs()])?;
        Ok(())
    }

    /// Remove index rows whose source document no longer exists.
    pub fn prune_embeddings(&mut self) -> Result<usize> {
        self.ensure_writable("清理向量索引")?;
        let keys: Vec<String> = self.embed_documents().iter().map(|d| d.doc_key.clone()).collect();
        let mut stmt = self.conn.prepare("SELECT doc_key FROM embeddings")?;
        let existing: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(0))?
            .flatten().collect();
        drop(stmt);
        let mut removed = 0;
        for k in existing {
            if !keys.contains(&k) {
                self.conn.execute("DELETE FROM embeddings WHERE doc_key=?1", params![k])?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Semantic search over stored vectors (cosine). Only rows embedded
    /// with `model` participate; scope filter matches lexical search.
    pub fn semantic_search(&self, query_vec: &[f32], model: &str, limit: usize, scope: &SearchScope) -> Vec<Citation> {
        let mut stmt = match self.conn.prepare(
            "SELECT kind,entity_id,chapter_id,title,content,vector FROM embeddings WHERE model=?1") {
            Ok(s) => s, Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![model], |r| Ok((
            r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
            r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, Vec<u8>>(5)?,
        )));
        let mut scored: Vec<Citation> = Vec::new();
        if let Ok(it) = rows {
            for (kind, id, chapter_id, title, content, blob) in it.flatten() {
                if !scope.allows(&kind, &id) { continue; }
                let score = cosine_similarity(query_vec, &blob_to_vec(&blob));
                if score > 0.0 {
                    scored.push(Citation { kind, id, chapter_id, title,
                        snippet: content.chars().take(90).collect::<String>().replace('\n', " "),
                        score });
                }
            }
        }
        scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(limit);
        scored
    }

    // ---- ODT export (v0.5.0) ----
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
    fn entity_refs_and_mentions() {
        assert_eq!(extract_mentions("@林晚舟 望向 #雾中人。", '@'), vec!["林晚舟"]);
        assert_eq!(extract_mentions("@林晚舟 望向 #雾中人。", '#'), vec!["雾中人"]);
        let root = temp_root("entity-refs");
        let mut p = Project::create(&root, "引用测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "场景").unwrap();
        p.write_scene_body(&sc.id, "zh", "@林晚舟 望向雾港，林晚舟想起雾中人。").unwrap();
        let mut c = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut c).unwrap();
        let mut e = WorldEntry { category: "Rules".into(), title: "雾中人".into(),
            body: "只说一半真话".into(), status: "Confirmed".into(), ..Default::default() };
        p.save_world_entry(&mut e).unwrap();
        let refs = p.scene_entity_refs(&sc.id);
        assert_eq!(refs.len(), 2);
        let lin = refs.iter().find(|r| r.name == "林晚舟").unwrap();
        assert_eq!(lin.count, 2);
        assert_eq!(lin.explicit, 1);
        let fog = refs.iter().find(|r| r.name == "雾中人").unwrap();
        assert_eq!(fog.count, 1);
        assert_eq!(fog.explicit, 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lexical_search_ranks_and_cites() {
        assert!(tokenize("雾港灯塔").contains(&"灯塔".to_string()));
        assert!(tokenize("Fog Harbor").contains(&"fog".to_string()));
        let root = temp_root("lexical");
        let mut p = Project::create(&root, "检索测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("第一章").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭，雾港的船只在雾散时靠岸。").unwrap();
        let mut e = WorldEntry { category: "Rules".into(), title: "雾中人".into(),
            body: "雾里的人影只说真话，但只说一半。".into(), status: "Confirmed".into(), ..Default::default() };
        p.save_world_entry(&mut e).unwrap();
        let hits = p.lexical_search("雾中人只说一半真话吗", 5);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].kind, "world");
        assert!(hits[0].title.contains("雾中人"));
        assert!(hits[0].score > 0.0);
        let hits2 = p.lexical_search("灯塔", 5);
        assert_eq!(hits2[0].kind, "scene");
        assert!(p.lexical_search("量子计算机", 5).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn search_scope_restricts_documents() {
        let root = temp_root("scope");
        let mut p = Project::create(&root, "范围测试", "", "中文", 0).unwrap();
        let ch = p.add_chapter("雾港").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭，雾港的船没有靠岸。").unwrap();
        let mut c = Character { name: "林晚舟".into(),
            background: "父亲是灯塔守夜人。".into(), ..Default::default() };
        p.save_character(&mut c).unwrap();
        // whole project finds both scene and character
        let all = p.lexical_search_scoped("灯塔", 6, &SearchScope::whole());
        assert!(all.iter().any(|x| x.kind == "scene"));
        assert!(all.iter().any(|x| x.kind == "character"));
        // character-only scope excludes the scene
        let scope = SearchScope { character_id: Some(c.id.clone()), ..Default::default() };
        let hits = p.lexical_search_scoped("灯塔", 6, &scope);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "character");
        // empty scope finds nothing
        assert!(p.lexical_search_scoped("灯塔", 6, &SearchScope::default()).is_empty());
        assert!(SearchScope::default().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn entity_refs_include_location_and_event() {
        let root = temp_root("refs-v04");
        let mut p = Project::create(&root, "引用", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh",
            "林晚舟回到雾港，想起灯塔大火那一夜。").unwrap();
        let mut c = Character { name: "林晚舟".into(), ..Default::default() };
        p.save_character(&mut c).unwrap();
        let mut e = WorldEntry { category: "Geography 地理".into(), title: "雾港".into(),
            status: "Confirmed".into(), ..Default::default() };
        p.save_world_entry(&mut e).unwrap();
        let mut ev = TimelineEvent { title: "灯塔大火".into(), ..Default::default() };
        p.save_timeline_event(&mut ev).unwrap();
        let refs = p.scene_entity_refs(&sc.id);
        let kinds: Vec<&str> = refs.iter().map(|r| r.kind.as_str()).collect();
        assert!(kinds.contains(&"character"), "{kinds:?}");
        assert!(kinds.contains(&"location"), "{kinds:?}");
        assert!(kinds.contains(&"event"), "{kinds:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn embeddings_incremental_and_semantic() {
        let root = temp_root("rag");
        let mut p = Project::create(&root, "RAG", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "灯塔").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭，守夜人失踪了。").unwrap();
        let mut e = WorldEntry { category: "Rules".into(), title: "雾中人".into(),
            body: "雾中人只说真话的一半。".into(), status: "Confirmed".into(), ..Default::default() };
        p.save_world_entry(&mut e).unwrap();
        let docs = p.embed_documents();
        assert!(docs.len() >= 2);
        let (indexed, total, stale) = p.embedding_status("bge-m3");
        assert_eq!(indexed, 0);
        assert_eq!(stale, total);
        // fake vectors only to test the storage layer (never shown in UI)
        for d in &docs {
            let v = if d.kind == "scene" { vec![1.0, 0.0] } else { vec![0.0, 1.0] };
            p.upsert_embedding(d, "bge-m3", &v).unwrap();
        }
        let (indexed, _, stale) = p.embedding_status("bge-m3");
        assert_eq!(indexed, total);
        assert_eq!(stale, 0);
        // different model => everything stale again
        assert_eq!(p.embedding_status("other-model").2, total);
        // semantic search ranks scene first for [1,0]
        let hits = p.semantic_search(&[1.0, 0.0], "bge-m3", 5, &SearchScope::whole());
        assert_eq!(hits[0].kind, "scene");
        assert!(hits[0].score > 0.99);
        // editing body makes exactly its chunk stale (incremental)
        p.write_scene_body(&sc.id, "zh", "灯塔熄灭了，雾更浓了。").unwrap();
        let (_, _, stale) = p.embedding_status("bge-m3");
        assert_eq!(stale, 1);
        // cosine + blob roundtrip
        assert!((cosine_similarity(&[1.0, 2.0], &[2.0, 4.0]) - 1.0).abs() < 1e-9);
        assert_eq!(cosine_similarity(&[1.0], &[1.0, 2.0]), 0.0);
        assert_eq!(blob_to_vec(&vec_to_blob(&[0.5, -1.25])), vec![0.5, -1.25]);
        assert!(p.upsert_embedding(&docs[0], "bge-m3", &[]).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lexical_synonym_and_alias_hits() {
        let root = temp_root("synonym");
        let mut p = Project::create(&root, "同义词", "", "中文", 0).unwrap();
        let ch = p.add_chapter("雾港").unwrap();
        let sc = p.add_scene(&ch.id, "抵达").unwrap();
        // body only ever says 灯塔 / 迷雾 never appears; query uses 灯台
        p.write_scene_body(&sc.id, "zh", "灯塔的光一明一灭，守夜人站在塔下。").unwrap();
        let mut term = Term { zh: "雾港".into(), en: "Fog Harbor".into(),
            ..Default::default() };
        p.save_term(&mut term).unwrap();
        // synonym expansion: 灯台 query hits the 灯塔 scene
        let hits = p.lexical_search("灯台", 5);
        assert!(hits.iter().any(|h| h.kind == "scene"), "{hits:?}");
        assert!(p.synonym_expansions("灯台").iter().any(|n| n == "灯台→灯塔"));
        // project alias expansion: Chinese query reaches the English term
        assert!(p.synonym_expansions("雾港").iter()
            .any(|n| n.contains("Fog Harbor") && n.contains("项目别名")));
        let hits2 = p.lexical_search("Fog Harbor", 5);
        assert!(hits2.iter().any(|h| h.kind == "term"), "{hits2:?}");
        // unrelated query still misses (expansion is bounded)
        assert!(p.lexical_search("量子计算机芯片", 5).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn index_state_persists_and_detail_reports_dim() {
        let root = temp_root("index-state");
        let mut p = Project::create(&root, "索引状态", "", "中文", 0).unwrap();
        let ch = p.add_chapter("章").unwrap();
        let sc = p.add_scene(&ch.id, "景").unwrap();
        p.write_scene_body(&sc.id, "zh", "灯塔的光。").unwrap();
        assert!(p.index_state().is_none());
        let docs = p.embed_documents();
        for d in &docs {
            p.upsert_embedding(d, "bge-m3", &[0.1, 0.2, 0.3]).unwrap();
        }
        let detail = p.embedding_detail("bge-m3");
        assert_eq!(detail.indexed, detail.total);
        assert_eq!(detail.dim, 3);
        assert!(detail.last_updated_at > 0);
        p.save_index_state(&IndexStateInfo {
            model: "bge-m3".into(),
            dim: detail.dim,
            indexed: detail.indexed as i64,
            total: detail.total as i64,
            stale: 0,
            last_run_at: 12345,
            last_status: "完成".into(),
        })
        .unwrap();
        // survives reopen (persisted in SQLite, old-project safe table)
        let dir = p.dir.clone();
        drop(p);
        let p2 = Project::open(&dir).unwrap();
        let state = p2.index_state().unwrap();
        assert_eq!(state.model, "bge-m3");
        assert_eq!(state.last_run_at, 12345);
        assert_eq!(state.last_status, "完成");
        let _ = std::fs::remove_dir_all(&root);
    }
}
