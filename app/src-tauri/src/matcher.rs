use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

const ICON_VEC_SIDE: usize = 20;
const ICON_VEC_LEN: usize = ICON_VEC_SIDE * ICON_VEC_SIDE * 3;
const ICON_MAGIC: &[u8; 5] = b"PPIC1";

#[derive(Debug, Clone, Deserialize)]
struct RawSearchItem {
    id: i64,
    name: String,
    kind: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    rank: i64,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    crop_species_id: Option<i64>,
    #[serde(default)]
    ingredient_tags: Vec<String>,
    #[serde(default)]
    gift_tag_ids: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawNpcLabel {
    #[serde(default)]
    emotion: i64,
    #[serde(default)]
    style: i64,
    #[serde(default)]
    label: String,
    #[serde(default)]
    tag_id: Option<i64>,
    #[serde(default)]
    item_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawNpc {
    id: i64,
    name: String,
    #[serde(default)]
    birthday: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    labels: Vec<RawNpcLabel>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawCookIngredient {
    #[serde(default)]
    id: Option<i64>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    expr: Option<String>,
    #[serde(default)]
    icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawCookItem {
    id: i64,
    name: String,
    #[serde(default)]
    itemid: Option<i64>,
    #[serde(default)]
    cookware_name: String,
    #[serde(default)]
    rank: i64,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    is_cooked: bool,
    #[serde(default)]
    ingredients: Vec<RawCookIngredient>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawRecipesPayload {
    #[serde(default)]
    cook: Vec<RawCookItem>,
}

#[derive(Debug, Clone)]
pub struct CookRecipeInfo {
    pub recipe_id: i64,
    pub itemid: Option<i64>,
    pub name: String,
    pub cookware_name: String,
    pub rank: i64,
    pub icon: Option<String>,
    pub route: String,
    pub ingredients: Vec<CookIngredientSlot>,
}

#[derive(Debug, Clone)]
pub struct CookIngredientSlot {
    pub id: Option<i64>,
    pub name: String,
    pub expr: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Clone)]
struct IndexRecord {
    id: i64,
    name: String,
    norm_name: String,
    kind: String,
    tag: String,
    norm_tag: String,
    rank: i64,
    icon: Option<String>,
    route: String,
    ingredient_tags: Vec<String>,
    gift_tag_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct NpcGiftProfile {
    pub id: i64,
    pub name: String,
    pub norm_name: String,
    pub icon: Option<String>,
    pub route: String,
    pub labels: Vec<NpcGiftLabelRule>,
}

#[derive(Debug, Clone)]
pub struct NpcGiftLabelRule {
    pub emotion: i64,
    pub style: i64,
    pub label: String,
    pub tag_id: Option<i64>,
    pub item_id: Option<i64>,
}

#[derive(Debug, Clone)]
struct IconVecEntry {
    rec_idx: usize,
    aspect: f32,
    vec: Vec<f32>,
    chroma: [f32; 3],
}

#[derive(Debug, Clone)]
struct IconFeat {
    aspect: f32,
    vec: Vec<f32>,
    chroma: [f32; 3],
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchCandidate {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub tag: String,
    pub rank: i64,
    pub icon: Option<String>,
    pub route: String,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CookingIngredientBrief {
    pub id: Option<i64>,
    pub name: String,
    pub icon: Option<String>,
    pub matched: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CookingContext {
    pub mode: String,
    pub dish_id: Option<i64>,
    pub dish_recipe_id: Option<i64>,
    pub dish_name: String,
    pub dish_icon: Option<String>,
    pub dish_route: Option<String>,
    pub is_ingredient: Option<bool>,
    pub matched_slots: Vec<String>,
    pub ingredients: Vec<CookingIngredientBrief>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FreeExploreDishHit {
    pub id: Option<i64>,
    pub recipe_id: i64,
    pub name: String,
    pub cookware: String,
    pub rank: i64,
    pub icon: Option<String>,
    pub route: String,
    pub slot_count: usize,
    pub matched_slots: Vec<String>,
    pub ingredients: Vec<CookingIngredientBrief>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FreeExploreContext {
    pub item_name: String,
    pub ingredient_tags: Vec<String>,
    pub detected_slot_count: Option<usize>,
    pub detected_cookware: Option<String>,
    pub recipes: Vec<FreeExploreDishHit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GiftPrefBrief {
    pub label: String,
    pub item_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GiftContext {
    pub mode: String,
    pub npc_id: i64,
    pub npc_name: String,
    pub npc_icon: Option<String>,
    pub npc_route: String,
    pub gift_id: Option<i64>,
    pub gift_name: Option<String>,
    pub gift_kind: Option<String>,
    pub gift_tag: Option<String>,
    pub gift_icon: Option<String>,
    pub gift_route: Option<String>,
    pub verdict: String,
    pub verdict_label: String,
    pub matched_labels: Vec<String>,
    pub loves: Vec<GiftPrefBrief>,
    pub likes: Vec<String>,
    pub dislikes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LookupOutcome {
    pub matched: bool,
    pub name: String,
    pub id: Option<i64>,
    pub kind: String,
    pub route: Option<String>,
    pub ocr_text: String,
    pub elapsed_ms: u64,
    pub candidates: Vec<MatchCandidate>,
    pub error: Option<String>,
    pub cooking_context: Option<CookingContext>,
    pub free_explore_context: Option<FreeExploreContext>,
    pub gift_context: Option<GiftContext>,
}

pub struct WikiMatcher {
    records: Vec<IndexRecord>,
    id_to_rec: HashMap<i64, usize>,
    icon_entries: Vec<IconVecEntry>,
    rec_to_icon: HashMap<usize, usize>,
    cook_recipes: Vec<CookRecipeInfo>,
    cook_by_itemid: HashMap<i64, usize>,
    cook_by_norm_name: HashMap<String, usize>,
    npc_profiles: Vec<NpcGiftProfile>,
    npc_by_id: HashMap<i64, usize>,
}

fn normalize_cjk_variant(ch: char) -> char {
    match ch {
        '睞' => '唻',
        '囉' => '啰',
        '嗎' => '吗',
        '麵' => '面',
        '糰' => '团',
        '魚' => '鱼',
        '鳥' => '鸟',
        '葉' => '叶',
        '龍' => '龙',
        '鳳' => '凤',
        '風' => '风',
        '雲' => '云',
        '電' => '电',
        '車' => '车',
        '門' => '门',
        '燈' => '灯',
        '紅' => '红',
        '藍' => '蓝',
        '綠' => '绿',
        '黃' => '黄',
        '圓' => '圆',
        '磚' => '砖',
        '樂' => '乐',
        _ => ch,
    }
}

fn normalize_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
            out.push(normalize_cjk_variant(ch));
        }
    }
    out
}

fn clean_ui_noise(norm_line: &str) -> String {
    let noise = [
        "未捐赠",
        "已捐赠",
        "丢在地上",
        "手持炫耀",
        "熟练度等级",
        "点击查看",
        "可使用",
        "详情",
        "探索菜肴",
        "开始烹饪",
        "食材不足",
    ];
    let mut s = norm_line.to_string();
    for nw in noise {
        s = s.replace(nw, "");
    }
    s
}

fn expr_matches_tags(expr: &str, item_tags: &[String]) -> bool {
    if expr.is_empty() || item_tags.is_empty() {
        return false;
    }
    for or_part in expr.split('|') {
        let mut all_ok = true;
        let mut has_tok = false;
        for and_tok in or_part.split('&') {
            let tok = and_tok.trim();
            if tok.is_empty() {
                continue;
            }
            has_tok = true;
            if !item_tags.iter().any(|t| t == tok) {
                all_ok = false;
                break;
            }
        }
        if has_tok && all_ok {
            return true;
        }
    }
    false
}

fn kind_keywords(kind: &str) -> &'static [&'static str] {
    match kind {
        "fish" => &["鱼", "河鱼", "海鱼"],
        "insect" => &["昆虫", "虫", "甲虫", "蝶", "蜂", "蝉"],
        "beach" => &["赶海", "蟹", "贝", "螺", "虾", "海胆", "海星", "棘皮"],
        "flower" => &["花", "鲜花", "种子", "花株"],
        "crop" => &["作物", "果实", "果苗"],
        "food" | "cook" => &["食物", "料理", "饮品", "菜谱", "力气"],
        "furniture" => &["家具", "摆件"],
        "clothing" => &["服饰", "帽子", "外套", "鞋", "装扮"],
        "quest" => &["任务道具", "任务"],
        _ => &[],
    }
}

fn build_route(kind: &str, id: i64, crop_species_id: Option<i64>, name: &str) -> String {
    match kind {
        "fish" | "insect" | "beach" => format!("/creature/{id}"),
        "crop" => {
            if let Some(sid) = crop_species_id {
                if sid == id {
                    format!("/crop/{sid}")
                } else {
                    format!("/crop/{sid}?variant={id}")
                }
            } else {
                format!("/item/{id}")
            }
        }
        "npc" => format!("/npc/{id}"),
        "cook" => format!("/recipes?tab=cook&q={name}"),
        _ => format!("/item/{id}"),
    }
}

fn dice_char_similarity(a: &str, b: &str) -> f32 {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.is_empty() || bc.is_empty() {
        return 0.0;
    }
    let mut used = vec![false; bc.len()];
    let mut common = 0usize;
    for &ch in &ac {
        for (j, &bch) in bc.iter().enumerate() {
            if !used[j] && ch == bch {
                used[j] = true;
                common += 1;
                break;
            }
        }
    }
    let sim = (2.0 * common as f32) / ((ac.len() + bc.len()) as f32);
    let mut order_bonus = 0.0f32;
    if ac.first() == bc.first() {
        order_bonus += 0.06;
    }
    if ac.last() == bc.last() {
        order_bonus += 0.06;
    }
    (sim + order_bonus).min(1.0)
}

fn normalize_chroma(sum_r: f32, sum_g: f32, sum_b: f32, count: usize) -> [f32; 3] {
    if count < 6 {
        return [0.0, 0.0, 0.0];
    }
    let inv_n = 1.0 / (count as f32);
    let r = sum_r * inv_n;
    let g = sum_g * inv_n;
    let b = sum_b * inv_n;
    let mean = (r + g + b) / 3.0;
    let cr = r - mean;
    let cg = g - mean;
    let cb = b - mean;
    let norm = (cr * cr + cg * cg + cb * cb).sqrt();
    if norm < 2.0 {
        [0.0, 0.0, 0.0]
    } else {
        [cr / norm, cg / norm, cb / norm]
    }
}

fn load_icon_index(path: &Path, id_to_rec: &HashMap<i64, usize>) -> (Vec<IconVecEntry>, HashMap<usize, usize>) {
    let Ok(bytes) = std::fs::read(path) else {
        return (Vec::new(), HashMap::new());
    };
    if bytes.len() < 13 || &bytes[0..5] != ICON_MAGIC {
        return (Vec::new(), HashMap::new());
    }
    let count = u32::from_le_bytes(bytes[5..9].try_into().unwrap()) as usize;
    let vec_len = u32::from_le_bytes(bytes[9..13].try_into().unwrap()) as usize;
    if vec_len != ICON_VEC_LEN {
        return (Vec::new(), HashMap::new());
    }
    let rec_stride = 8 + 4 + vec_len;
    let mut pos = 13usize;
    let mut out = Vec::with_capacity(count);
    let mut rec_to_icon = HashMap::with_capacity(count);
    for _ in 0..count {
        if pos + rec_stride > bytes.len() {
            break;
        }
        let iid = i64::from_le_bytes(bytes[pos..pos + 8].try_into().unwrap());
        let ar = f32::from_le_bytes(bytes[pos + 8..pos + 12].try_into().unwrap());
        let qslice = &bytes[pos + 12..pos + 12 + vec_len];
        pos += rec_stride;

        if let Some(&rec_idx) = id_to_rec.get(&iid) {
            let mut vf = Vec::with_capacity(vec_len);
            let mut sq_sum = 0.0f32;
            let (mut cr_sum, mut cg_sum, mut cb_sum, mut fg_cnt) = (0.0f32, 0.0f32, 0.0f32, 0usize);
            for chunk in qslice.as_chunks::<3>().0 {
                let dr = (chunk[0] as i8) as f32;
                let dg = (chunk[1] as i8) as f32;
                let db = (chunk[2] as i8) as f32;
                sq_sum += dr * dr + dg * dg + db * db;
                vf.push(dr);
                vf.push(dg);
                vf.push(db);
                if dr.abs() + dg.abs() + db.abs() > 10.0 {
                    cr_sum += dr;
                    cg_sum += dg;
                    cb_sum += db;
                    fg_cnt += 1;
                }
            }
            let inv = if sq_sum > 0.0 { 1.0 / sq_sum.sqrt() } else { 1.0 };
            for v in &mut vf {
                *v *= inv;
            }
            let chroma = normalize_chroma(cr_sum, cg_sum, cb_sum, fg_cnt);
            let eidx = out.len();
            out.push(IconVecEntry {
                rec_idx,
                aspect: ar,
                vec: vf,
                chroma,
            });
            rec_to_icon.entry(rec_idx).or_insert(eidx);
        }
    }
    (out, rec_to_icon)
}

fn extract_screenshot_icon_feat(bgra: &[u8], w: u32, h: u32) -> Option<IconFeat> {
    if w < 16 || h < 16 {
        return None;
    }
    let mut min_x = w;
    let mut max_x = 0u32;
    let mut min_y = h;
    let mut max_y = 0u32;

    for y in 0..h {
        let in_top_arch = y * 3 < h;
        for x in 0..w {
            // Skip rounded top-left/top-right card corners outside the cream portrait dome
            if in_top_arch && (x * 4 < w || x * 4 > w * 3) {
                continue;
            }
            let idx = ((y * w + x) as usize) * 4;
            let b = bgra[idx] as i32;
            let g = bgra[idx + 1] as i32;
            let r = bgra[idx + 2] as i32;
            if (r - 235).abs() + (g - 230).abs() + (b - 214).abs() > 36 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    let (bx0, bx1, by0, by1) = if min_x < max_x && min_y < max_y {
        (min_x, max_x + 1, min_y, max_y + 1)
    } else {
        (0, w, 0, h)
    };
    let cw = (bx1 - bx0).max(1);
    let ch = (by1 - by0).max(1);
    let ar = (cw as f32) / (ch as f32);

    // Pad tight bounding box to centered square on cream background #EBE6D6
    let sq = cw.max(ch);
    let pad_x = (sq - cw) / 2;
    let pad_y = (sq - ch) / 2;

    let mut raw = Vec::with_capacity(ICON_VEC_LEN);
    let mut sq_sum = 0.0f32;
    let (mut cr_sum, mut cg_sum, mut cb_sum, mut fg_cnt) = (0.0f32, 0.0f32, 0.0f32, 0usize);
    let step = (sq as f32) / (ICON_VEC_SIDE as f32);

    for iy in 0..ICON_VEC_SIDE {
        let sy_sq = ((iy as f32 + 0.5) * step - 0.5).floor();
        for ix in 0..ICON_VEC_SIDE {
            let sx_sq = ((ix as f32 + 0.5) * step - 0.5).floor();
            let lx = sx_sq as i32 - pad_x as i32;
            let ly = sy_sq as i32 - pad_y as i32;
            let (r, g, b) = if lx >= 0 && lx < cw as i32 && ly >= 0 && ly < ch as i32 {
                let px = bx0 + lx as u32;
                let py = by0 + ly as u32;
                let idx = ((py * w + px) as usize) * 4;
                (bgra[idx + 2] as f32, bgra[idx + 1] as f32, bgra[idx] as f32)
            } else {
                (235.0, 230.0, 214.0)
            };
            let dr = r - 235.0;
            let dg = g - 230.0;
            let db = b - 214.0;
            if dr.abs() + dg.abs() + db.abs() > 36.0 {
                cr_sum += r;
                cg_sum += g;
                cb_sum += b;
                fg_cnt += 1;
            }
            sq_sum += dr * dr + dg * dg + db * db;
            raw.push(dr);
            raw.push(dg);
            raw.push(db);
        }
    }

    let inv = if sq_sum > 0.0 { 1.0 / sq_sum.sqrt() } else { 1.0 };
    for v in &mut raw {
        *v *= inv;
    }
    let chroma = normalize_chroma(cr_sum, cg_sum, cb_sum, fg_cnt);
    Some(IconFeat {
        aspect: ar,
        vec: raw,
        chroma,
    })
}

fn icon_similarity(q: &IconFeat, entry: &IconVecEntry) -> (f32, f32) {
    let spatial: f32 = q.vec.iter().zip(entry.vec.iter()).map(|(a, b)| a * b).sum();
    let has_chroma = (q.chroma[0] != 0.0 || q.chroma[1] != 0.0)
        && (entry.chroma[0] != 0.0 || entry.chroma[1] != 0.0);
    let combined = if has_chroma {
        let ch = q.chroma[0] * entry.chroma[0]
            + q.chroma[1] * entry.chroma[1]
            + q.chroma[2] * entry.chroma[2];
        0.40 * spatial + 0.60 * ch
    } else {
        spatial
    };
    let ar_diff = (q.aspect - entry.aspect).abs();
    let penalty = if ar_diff > 0.55 { (ar_diff - 0.55) * 0.25 } else { 0.0 };
    (spatial, combined - penalty)
}

impl WikiMatcher {
    pub fn empty() -> Self {
        Self {
            records: Vec::new(),
            id_to_rec: HashMap::new(),
            icon_entries: Vec::new(),
            rec_to_icon: HashMap::new(),
            cook_recipes: Vec::new(),
            cook_by_itemid: HashMap::new(),
            cook_by_norm_name: HashMap::new(),
            npc_profiles: Vec::new(),
            npc_by_id: HashMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn load_from_dir(modules_dir: &Path) -> Result<Self, String> {
        let mut records: Vec<IndexRecord> = Vec::new();
        let mut id_to_rec: HashMap<i64, usize> = HashMap::new();

        let search_raw = std::fs::read_to_string(modules_dir.join("search_index.json"))
            .map_err(|e| format!("Failed reading search_index.json: {e}"))?;
        let items: Vec<RawSearchItem> =
            serde_json::from_str(&search_raw).map_err(|e| format!("Invalid search_index.json: {e}"))?;
        for it in items {
            let norm_name = normalize_text(&it.name);
            if norm_name.is_empty() {
                continue;
            }
            let route = build_route(&it.kind, it.id, it.crop_species_id, &it.name);
            let idx = records.len();
            id_to_rec.entry(it.id).or_insert(idx);
            records.push(IndexRecord {
                id: it.id,
                norm_tag: normalize_text(&it.tag),
                name: it.name,
                norm_name,
                kind: it.kind,
                tag: it.tag,
                rank: it.rank,
                icon: it.icon,
                route,
                ingredient_tags: it.ingredient_tags,
                gift_tag_ids: it.gift_tag_ids,
            });
        }

        let mut npc_profiles = Vec::new();
        let mut npc_by_id = HashMap::new();
        let npc_raw = std::fs::read_to_string(modules_dir.join("npc_gifts.json"))
            .or_else(|_| std::fs::read_to_string(modules_dir.join("npcs.json")));
        if let Ok(raw_str) = npc_raw {
            if let Ok(npcs) = serde_json::from_str::<Vec<RawNpc>>(&raw_str) {
                for n in npcs {
                    let norm_name = normalize_text(&n.name);
                    if norm_name.is_empty() {
                        continue;
                    }
                    let tag = if n.birthday.is_empty() {
                        "居民".to_string()
                    } else {
                        n.birthday
                    };
                    let route = build_route("npc", n.id, None, &n.name);
                    let rules: Vec<NpcGiftLabelRule> = n
                        .labels
                        .into_iter()
                        .filter(|l| matches!(l.emotion, 1 | 2 | 4) && !l.label.is_empty())
                        .map(|l| NpcGiftLabelRule {
                            emotion: l.emotion,
                            style: l.style,
                            label: l.label,
                            tag_id: l.tag_id,
                            item_id: l.item_id,
                        })
                        .collect();
                    let pidx = npc_profiles.len();
                    npc_by_id.insert(n.id, pidx);
                    npc_profiles.push(NpcGiftProfile {
                        id: n.id,
                        name: n.name.clone(),
                        norm_name: norm_name.clone(),
                        icon: n.icon.clone(),
                        route: route.clone(),
                        labels: rules,
                    });
                    records.push(IndexRecord {
                        id: n.id,
                        route,
                        name: n.name,
                        norm_name,
                        kind: "npc".to_string(),
                        norm_tag: normalize_text(&tag),
                        tag,
                        rank: 0,
                        icon: n.icon,
                        ingredient_tags: Vec::new(),
                        gift_tag_ids: Vec::new(),
                    });
                }
            }
        }

        let mut cook_recipes = Vec::new();
        let mut cook_by_itemid = HashMap::new();
        let mut cook_by_norm_name = HashMap::new();

        if let Ok(rec_raw) = std::fs::read_to_string(modules_dir.join("recipes.json")) {
            if let Ok(payload) = serde_json::from_str::<RawRecipesPayload>(&rec_raw) {
                for c in payload.cook {
                    let norm_name = normalize_text(&c.name);
                    if norm_name.is_empty() {
                        continue;
                    }
                    let tag = if c.cookware_name.is_empty() {
                        "料理".to_string()
                    } else {
                        c.cookware_name.clone()
                    };
                    let direct_route = c
                        .itemid
                        .and_then(|fid| id_to_rec.get(&fid).map(|&ri| records[ri].route.clone()))
                        .unwrap_or_else(|| build_route("cook", c.id, None, &c.name));

                    let slots: Vec<CookIngredientSlot> = c
                        .ingredients
                        .into_iter()
                        .map(|g| CookIngredientSlot {
                            id: g.id,
                            name: g.name,
                            expr: g.expr,
                            icon: g.icon,
                        })
                        .collect();

                    let cidx = cook_recipes.len();
                    if let Some(fid) = c.itemid {
                        cook_by_itemid.entry(fid).or_insert(cidx);
                    }
                    if c.is_cooked {
                        cook_by_norm_name.insert(norm_name.clone(), cidx);
                    } else {
                        cook_by_norm_name.entry(norm_name.clone()).or_insert(cidx);
                    }

                    cook_recipes.push(CookRecipeInfo {
                        recipe_id: c.id,
                        itemid: c.itemid,
                        name: c.name.clone(),
                        cookware_name: c.cookware_name,
                        rank: c.rank,
                        icon: c.icon.clone(),
                        route: direct_route,
                        ingredients: slots,
                    });

                    records.push(IndexRecord {
                        id: c.id,
                        route: build_route("cook", c.id, None, &c.name),
                        name: c.name,
                        norm_name,
                        kind: "cook".to_string(),
                        norm_tag: normalize_text(&tag),
                        tag,
                        rank: c.rank,
                        icon: c.icon,
                        ingredient_tags: Vec::new(),
                        gift_tag_ids: Vec::new(),
                    });
                }
            }
        }

        let (icon_entries, rec_to_icon) =
            load_icon_index(&modules_dir.join("icon_index.bin"), &id_to_rec);
        Ok(Self {
            records,
            id_to_rec,
            icon_entries,
            rec_to_icon,
            cook_recipes,
            cook_by_itemid,
            cook_by_norm_name,
            npc_profiles,
            npc_by_id,
        })
    }

    pub fn has_icon_index(&self) -> bool {
        !self.icon_entries.is_empty()
    }

    pub fn search_catalog(&self, query: &str, limit: usize) -> Vec<MatchCandidate> {
        let q_raw = query.trim();
        let q_norm = normalize_text(q_raw);
        if q_raw.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(f32, &IndexRecord)> = Vec::new();
        for rec in &self.records {
            if rec.tag == "花套组" || rec.tag == "烹饪套组" {
                continue;
            }
            let id_match = q_raw.chars().all(|c| c.is_ascii_digit()) && rec.id.to_string() == q_raw;
            let score = if id_match {
                2.0
            } else if !q_norm.is_empty() && rec.norm_name == q_norm {
                1.6
            } else if !q_norm.is_empty() && rec.norm_name.starts_with(&q_norm) {
                1.3
            } else if !q_norm.is_empty() && rec.norm_name.contains(&q_norm) {
                1.1
            } else if !q_norm.is_empty() && rec.norm_tag.contains(&q_norm) {
                0.85
            } else {
                continue;
            };
            hits.push((score, rec));
        }
        hits.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.norm_name.len().cmp(&b.1.norm_name.len()))
                .then_with(|| a.1.id.cmp(&b.1.id))
        });

        let mut out = Vec::new();
        let mut seen_routes = std::collections::HashSet::new();
        for (score, rec) in hits {
            if !seen_routes.insert(rec.route.clone()) {
                continue;
            }
            out.push(MatchCandidate {
                id: rec.id,
                name: rec.name.clone(),
                kind: rec.kind.clone(),
                tag: rec.tag.clone(),
                rank: rec.rank,
                icon: rec.icon.clone(),
                route: rec.route.clone(),
                score,
            });
            if out.len() >= limit.max(1) {
                break;
            }
        }
        out
    }

    pub fn match_ocr_lines_with_icon(
        &self,
        lines: &[String],
        icon_crop: Option<(&[u8], u32, u32)>,
        elapsed_ms: u64,
    ) -> LookupOutcome {
        self.match_ocr_lines_filtered(lines, icon_crop, elapsed_ms, false)
    }

    pub fn match_cook_ocr_lines_with_icon(
        &self,
        lines: &[String],
        icon_crop: Option<(&[u8], u32, u32)>,
        elapsed_ms: u64,
    ) -> LookupOutcome {
        self.match_ocr_lines_filtered(lines, icon_crop, elapsed_ms, true)
    }

    fn match_ocr_lines_filtered(
        &self,
        lines: &[String],
        icon_crop: Option<(&[u8], u32, u32)>,
        elapsed_ms: u64,
        cook_only: bool,
    ) -> LookupOutcome {
        let joined = lines.join(" | ");
        let cleaned_lines: Vec<String> = lines
            .iter()
            .map(|l| clean_ui_noise(&normalize_text(l)))
            .filter(|l| l.chars().count() >= 2)
            .collect();
        let all_norm = clean_ui_noise(&normalize_text(&lines.join("")));

        if all_norm.is_empty() {
            return LookupOutcome {
                matched: false,
                name: String::new(),
                id: None,
                kind: String::new(),
                route: None,
                ocr_text: joined,
                elapsed_ms,
                candidates: Vec::new(),
                error: Some("未在选中弹窗位置识别到物品名称，请在上方搜索框手动输入".into()),
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            };
        }

        let mut scored: Vec<(f32, usize, bool, usize)> = Vec::new();
        for (rec_idx, rec) in self.records.iter().enumerate() {
            if rec.tag == "花套组" || rec.tag == "烹饪套组" {
                continue;
            }
            if cook_only && rec.kind != "food" && rec.kind != "cook" {
                continue;
            }
            let mut base = 0.0f32;
            let mut exact_hit = false;
            let name_len = rec.norm_name.chars().count();

            for (idx, cl) in cleaned_lines.iter().enumerate() {
                if cl == &rec.norm_name {
                    exact_hit = true;
                    base = base.max(1.25 - (idx as f32) * 0.04);
                } else if name_len >= 2 && cl.contains(&rec.norm_name) {
                    let ratio = (name_len as f32) / (cl.chars().count().max(1) as f32);
                    base = base.max(0.68 + ratio * 0.34 - (idx as f32) * 0.03);
                } else if cl.chars().count() >= 2 && rec.norm_name.contains(cl.as_str()) {
                    let ratio = (cl.chars().count() as f32) / (name_len.max(1) as f32);
                    if ratio >= 0.40 {
                        base = base.max(0.78 + ratio * 0.22 - (idx as f32) * 0.03);
                    }
                }
            }

            if base < 0.85 && name_len >= 2 && all_norm.contains(&rec.norm_name) {
                base = base.max(0.76 + ((name_len as f32).min(8.0) * 0.015));
            }

            if base < 0.92 {
                for (idx, cl) in cleaned_lines.iter().take(2).enumerate() {
                    let cl_len = cl.chars().count();
                    let sim = dice_char_similarity(cl, &rec.norm_name);
                    if sim >= 0.72 && (cl_len as isize - name_len as isize).abs() <= 1 {
                        base = base.max(sim * (0.98 - (idx as f32) * 0.04));
                    } else if sim >= 0.68 {
                        base = base.max(sim * (0.88 - (idx as f32) * 0.05));
                    } else if cl_len == 2 && name_len == 2 {
                        let ac: Vec<char> = cl.chars().collect();
                        let bc: Vec<char> = rec.norm_name.chars().collect();
                        if ac[0] == bc[0] || ac[1] == bc[1] {
                            base = base.max(0.62 - (idx as f32) * 0.04);
                        }
                    }
                }
            }

            if base < 0.60 {
                continue;
            }

            let mut ctx_bonus = 0.0f32;
            if !rec.norm_tag.is_empty() && all_norm.contains(&rec.norm_tag) {
                ctx_bonus += 0.14;
            }
            for kw in kind_keywords(&rec.kind) {
                if all_norm.contains(kw) {
                    ctx_bonus += 0.06;
                    break;
                }
            }
            let kind_tie = if rec.kind == "cook" { 0 } else { 1 };
            scored.push((base + ctx_bonus, kind_tie, exact_hit, rec_idx));
        }

        let sort_scored = |list: &mut Vec<(f32, usize, bool, usize)>, records: &[IndexRecord]| {
            list.sort_by(|a, b| {
                let ra = &records[a.3];
                let rb = &records[b.3];
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| rb.norm_name.len().cmp(&ra.norm_name.len()))
                    .then_with(|| ra.id.cmp(&rb.id))
            });
        };
        sort_scored(&mut scored, &self.records);

        if let Some((ibgra, iw, ih)) = icon_crop {
            if !scored.is_empty() && !self.rec_to_icon.is_empty() {
                let top_score = scored[0].0;
                let top_exact = scored[0].2;
                let has_close_tie = scored
                    .get(1)
                    .map(|s| top_score - s.0 <= 0.16 && self.records[s.3].route != self.records[scored[0].3].route)
                    .unwrap_or(false);
                if !top_exact || has_close_tie {
                    let icon_window = if !top_exact { 0.28 } else { 0.22 };
                    if let Some(qfeat) = extract_screenshot_icon_feat(ibgra, iw, ih) {
                        for item in scored.iter_mut().take(24) {
                            if top_score - item.0 > icon_window {
                                break;
                            }
                            if let Some(&eidx) = self.rec_to_icon.get(&item.3) {
                                let (_, sim) = icon_similarity(&qfeat, &self.icon_entries[eidx]);
                                item.0 += sim * 0.35;
                            }
                        }
                        sort_scored(&mut scored, &self.records);
                    }
                }
            }
        }

        let mut candidates = Vec::new();
        let mut seen_routes = std::collections::HashSet::new();
        for (score, _, _, rec_idx) in scored {
            let rec = &self.records[rec_idx];
            if !seen_routes.insert(rec.route.clone()) {
                continue;
            }
            candidates.push(MatchCandidate {
                id: rec.id,
                name: rec.name.clone(),
                kind: rec.kind.clone(),
                tag: rec.tag.clone(),
                rank: rec.rank,
                icon: rec.icon.clone(),
                route: rec.route.clone(),
                score,
            });
            if candidates.len() >= 5 {
                break;
            }
        }

        if let Some(best) = candidates.first().cloned() {
            LookupOutcome {
                matched: true,
                name: best.name,
                id: Some(best.id),
                kind: best.kind,
                route: Some(best.route),
                ocr_text: joined,
                elapsed_ms,
                candidates,
                error: None,
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            }
        } else {
            LookupOutcome {
                matched: false,
                name: String::new(),
                id: None,
                kind: String::new(),
                route: None,
                ocr_text: joined,
                elapsed_ms,
                candidates: Vec::new(),
                error: None,
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            }
        }
    }

    pub fn match_icon_bgra(
        &self,
        bgra: &[u8],
        w: u32,
        h: u32,
        ocr_hint: &str,
        elapsed_ms: u64,
    ) -> LookupOutcome {
        self.match_icon_bgra_filtered(bgra, w, h, ocr_hint, elapsed_ms, false)
    }

    pub fn match_cook_icon_bgra(
        &self,
        bgra: &[u8],
        w: u32,
        h: u32,
        ocr_hint: &str,
        elapsed_ms: u64,
    ) -> LookupOutcome {
        self.match_icon_bgra_filtered(bgra, w, h, ocr_hint, elapsed_ms, true)
    }

    fn match_icon_bgra_filtered(
        &self,
        bgra: &[u8],
        w: u32,
        h: u32,
        ocr_hint: &str,
        elapsed_ms: u64,
        cook_only: bool,
    ) -> LookupOutcome {
        if self.icon_entries.is_empty() {
            return LookupOutcome {
                matched: false,
                name: String::new(),
                id: None,
                kind: String::new(),
                route: None,
                ocr_text: ocr_hint.to_string(),
                elapsed_ms,
                candidates: Vec::new(),
                error: None,
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            };
        }
        let Some(qfeat) = extract_screenshot_icon_feat(bgra, w, h) else {
            return LookupOutcome {
                matched: false,
                name: String::new(),
                id: None,
                kind: String::new(),
                route: None,
                ocr_text: ocr_hint.to_string(),
                elapsed_ms,
                candidates: Vec::new(),
                error: None,
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            };
        };

        let mut scored: Vec<(f32, &IndexRecord)> = Vec::new();
        for entry in &self.icon_entries {
            let rec = &self.records[entry.rec_idx];
            if rec.tag == "花套组" || rec.tag == "烹饪套组" {
                continue;
            }
            if cook_only && rec.kind != "food" && rec.kind != "cook" {
                continue;
            }
            if (qfeat.aspect - entry.aspect).abs() > 0.45 {
                continue;
            }
            let (spatial, combined) = icon_similarity(&qfeat, entry);
            if spatial >= 0.70 {
                scored.push((combined, rec));
            }
        }

        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.id.cmp(&b.1.id))
        });

        let mut candidates = Vec::new();
        let mut seen_routes = std::collections::HashSet::new();
        for (score, rec) in scored {
            if !seen_routes.insert(rec.route.clone()) {
                continue;
            }
            candidates.push(MatchCandidate {
                id: rec.id,
                name: rec.name.clone(),
                kind: rec.kind.clone(),
                tag: rec.tag.clone(),
                rank: rec.rank,
                icon: rec.icon.clone(),
                route: rec.route.clone(),
                score,
            });
            if candidates.len() >= 5 {
                break;
            }
        }

        if let Some(best) = candidates.first().cloned() {
            let text = if ocr_hint.is_empty() {
                format!("图标识别 ({:.0}%)", best.score * 100.0)
            } else {
                format!("{ocr_hint} -> 图标匹配 ({:.0}%)", best.score * 100.0)
            };
            LookupOutcome {
                matched: true,
                name: best.name,
                id: Some(best.id),
                kind: best.kind,
                route: Some(best.route),
                ocr_text: text,
                elapsed_ms,
                candidates,
                error: None,
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            }
        } else {
            LookupOutcome {
                matched: false,
                name: String::new(),
                id: None,
                kind: String::new(),
                route: None,
                ocr_text: ocr_hint.to_string(),
                elapsed_ms,
                candidates: Vec::new(),
                error: None,
                cooking_context: None,
                free_explore_context: None,
                gift_context: None,
            }
        }
    }

    pub fn find_cook_recipe_for_outcome(&self, outcome: &LookupOutcome) -> Option<&CookRecipeInfo> {
        if let Some(iid) = outcome.id {
            if let Some(&cidx) = self.cook_by_itemid.get(&iid) {
                return Some(&self.cook_recipes[cidx]);
            }
            if let Some(found) = self.cook_recipes.iter().find(|r| r.recipe_id == iid) {
                return Some(found);
            }
        }
        let norm = normalize_text(&outcome.name);
        self.cook_by_norm_name
            .get(&norm)
            .map(|&cidx| &self.cook_recipes[cidx])
    }

    pub fn build_cooking_context(
        &self,
        mode: &str,
        dish: &CookRecipeInfo,
        selected_item: Option<&LookupOutcome>,
    ) -> CookingContext {
        let item_rec = selected_item
            .and_then(|o| o.id)
            .and_then(|iid| self.id_to_rec.get(&iid).map(|&ri| &self.records[ri]));

        let mut matched_slots = Vec::new();
        let mut ingredients = Vec::with_capacity(dish.ingredients.len());
        for (idx, slot) in dish.ingredients.iter().enumerate() {
            let slot_matched = if let Some(rec) = item_rec {
                if let Some(req_id) = slot.id {
                    rec.id == req_id
                } else if let Some(ref expr) = slot.expr {
                    expr_matches_tags(expr, &rec.ingredient_tags)
                } else {
                    false
                }
            } else {
                false
            };
            if slot_matched {
                matched_slots.push(format!("第{}格：{}", idx + 1, slot.name));
            }
            ingredients.push(CookingIngredientBrief {
                id: slot.id,
                name: slot.name.clone(),
                icon: slot.icon.clone(),
                matched: slot_matched,
            });
        }

        let is_ingredient = selected_item.map(|_| !matched_slots.is_empty());
        CookingContext {
            mode: mode.to_string(),
            dish_id: dish.itemid,
            dish_recipe_id: Some(dish.recipe_id),
            dish_name: dish.name.clone(),
            dish_icon: dish.icon.clone(),
            dish_route: Some(dish.route.clone()),
            is_ingredient,
            matched_slots,
            ingredients,
        }
    }

    pub fn build_free_explore_context(
        &self,
        item: &LookupOutcome,
        detected_slot_count: Option<usize>,
        detected_cookware: Option<String>,
    ) -> Option<FreeExploreContext> {
        let iid = item.id?;
        let &ri = self.id_to_rec.get(&iid)?;
        let rec = &self.records[ri];
        let mut hits: Vec<FreeExploreDishHit> = Vec::new();

        for dish in &self.cook_recipes {
            if dish.ingredients.is_empty() {
                continue;
            }
            let mut matched_slots = Vec::new();
            let mut ingredients = Vec::with_capacity(dish.ingredients.len());
            for (idx, slot) in dish.ingredients.iter().enumerate() {
                let slot_matched = if let Some(req_id) = slot.id {
                    rec.id == req_id
                } else if let Some(ref expr) = slot.expr {
                    expr_matches_tags(expr, &rec.ingredient_tags)
                } else {
                    false
                };
                if slot_matched {
                    matched_slots.push(format!("第{}格：{}", idx + 1, slot.name));
                }
                ingredients.push(CookingIngredientBrief {
                    id: slot.id,
                    name: slot.name.clone(),
                    icon: slot.icon.clone(),
                    matched: slot_matched,
                });
            }
            if !matched_slots.is_empty() {
                hits.push(FreeExploreDishHit {
                    id: dish.itemid,
                    recipe_id: dish.recipe_id,
                    name: dish.name.clone(),
                    cookware: dish.cookware_name.clone(),
                    rank: dish.rank,
                    icon: dish.icon.clone(),
                    route: dish.route.clone(),
                    slot_count: dish.ingredients.len(),
                    matched_slots,
                    ingredients,
                });
            }
        }

        hits.sort_by(|a, b| {
            let a_cw = detected_cookware.as_deref().is_some_and(|cw| a.cookware == cw);
            let b_cw = detected_cookware.as_deref().is_some_and(|cw| b.cookware == cw);
            let a_sc = detected_slot_count == Some(a.slot_count);
            let b_sc = detected_slot_count == Some(b.slot_count);
            b_cw.cmp(&a_cw)
                .then_with(|| b_sc.cmp(&a_sc))
                .then_with(|| a.slot_count.cmp(&b.slot_count))
                .then_with(|| b.rank.cmp(&a.rank))
                .then_with(|| a.recipe_id.cmp(&b.recipe_id))
        });

        Some(FreeExploreContext {
            item_name: rec.name.clone(),
            ingredient_tags: rec.ingredient_tags.clone(),
            detected_slot_count,
            detected_cookware,
            recipes: hits,
        })
    }

    /// Match a gift UI top-left HUD OCR batch ("赠礼：多杰朗" / "展开喜好清单") to an NPC ID.
    pub fn match_npc_gift_header(&self, lines: &[String]) -> Option<i64> {
        if lines.is_empty() || self.npc_profiles.is_empty() {
            return None;
        }
        let joined_norm = normalize_text(&lines.join(""));
        let has_gift_cue = joined_norm.contains("赠礼")
            || joined_norm.contains("赠送")
            || joined_norm.contains("喜好清单")
            || joined_norm.contains("展开喜好")
            || joined_norm.contains("收起喜好");
        if !has_gift_cue {
            return None;
        }

        let cleaned = joined_norm
            .replace("赠礼", "")
            .replace("展开喜好清单", "")
            .replace("收起喜好清单", "")
            .replace("喜好清单", "");

        let mut best: Option<(f32, i64)> = None;
        for npc in &self.npc_profiles {
            if joined_norm.contains(&npc.norm_name) || cleaned.contains(&npc.norm_name) {
                let sc = 1.0 + (npc.norm_name.chars().count() as f32) * 0.05;
                if best.is_none_or(|(bs, _)| sc > bs) {
                    best = Some((sc, npc.id));
                }
                continue;
            }
            for raw_line in lines {
                let nl = normalize_text(raw_line)
                    .replace("赠礼", "")
                    .replace("展开喜好清单", "")
                    .replace("收起喜好清单", "");
                if nl.chars().count() < 2 {
                    continue;
                }
                let sim = dice_char_similarity(&nl, &npc.norm_name);
                if sim >= 0.72 && best.is_none_or(|(bs, _)| sim > bs) {
                    best = Some((sim, npc.id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    pub fn get_npc_profile(&self, npc_id: i64) -> Option<&NpcGiftProfile> {
        self.npc_by_id.get(&npc_id).map(|&idx| &self.npc_profiles[idx])
    }

    pub fn build_gift_context(
        &self,
        npc_id: i64,
        gift_outcome: Option<&LookupOutcome>,
    ) -> Option<GiftContext> {
        let npc = self.get_npc_profile(npc_id)?;

        let loves: Vec<GiftPrefBrief> = npc
            .labels
            .iter()
            .filter(|l| l.emotion == 1)
            .map(|l| GiftPrefBrief {
                label: l.label.clone(),
                item_id: l.item_id,
            })
            .collect();
        let likes: Vec<String> = npc
            .labels
            .iter()
            .filter(|l| l.emotion == 2)
            .map(|l| l.label.clone())
            .collect();
        let dislikes: Vec<String> = npc
            .labels
            .iter()
            .filter(|l| l.emotion == 4)
            .map(|l| l.label.clone())
            .collect();

        let Some(gift) = gift_outcome.filter(|g| g.matched) else {
            return Some(GiftContext {
                mode: "npc_overview".to_string(),
                npc_id: npc.id,
                npc_name: npc.name.clone(),
                npc_icon: npc.icon.clone(),
                npc_route: npc.route.clone(),
                gift_id: None,
                gift_name: None,
                gift_kind: None,
                gift_tag: None,
                gift_icon: None,
                gift_route: None,
                verdict: "overview".to_string(),
                verdict_label: "居民赠礼偏好".to_string(),
                matched_labels: Vec::new(),
                loves,
                likes,
                dislikes,
            });
        };

        let gift_rec = gift
            .id
            .and_then(|gid| self.id_to_rec.get(&gid).map(|&ri| &self.records[ri]));
        let gift_tag_ids: &[i64] = gift_rec.map(|r| r.gift_tag_ids.as_slice()).unwrap_or(&[]);

        let mut dislike_hits: Vec<String> = Vec::new();
        let mut love_hits: Vec<String> = Vec::new();
        let mut like_hits: Vec<String> = Vec::new();

        for lb in &npc.labels {
            let exact_match = lb.style == 2
                && gift.id.is_some()
                && lb.item_id == gift.id;
            let tag_match = lb.style == 1
                && lb.tag_id.is_some_and(|tid| gift_tag_ids.contains(&tid));

            if !exact_match && !tag_match {
                continue;
            }
            match lb.emotion {
                4 => dislike_hits.push(lb.label.clone()),
                1 => love_hits.push(lb.label.clone()),
                2 => like_hits.push(lb.label.clone()),
                _ => {}
            }
        }

        let (verdict, verdict_label, matched_labels) = if !dislike_hits.is_empty() {
            ("dislike".to_string(), "反感礼物".to_string(), dislike_hits)
        } else if !love_hits.is_empty() {
            ("love".to_string(), "最爱礼物".to_string(), love_hits)
        } else if !like_hits.is_empty() {
            ("like".to_string(), "好感礼物".to_string(), like_hits)
        } else {
            ("normal".to_string(), "普通礼物".to_string(), Vec::new())
        };

        let gift_icon = gift_rec
            .and_then(|r| r.icon.clone())
            .or_else(|| gift.candidates.first().and_then(|c| c.icon.clone()));
        let gift_tag = gift_rec
            .map(|r| r.tag.clone())
            .filter(|t| !t.is_empty());

        Some(GiftContext {
            mode: "gift_evaluate".to_string(),
            npc_id: npc.id,
            npc_name: npc.name.clone(),
            npc_icon: npc.icon.clone(),
            npc_route: npc.route.clone(),
            gift_id: gift.id,
            gift_name: Some(gift.name.clone()),
            gift_kind: Some(gift.kind.clone()),
            gift_tag,
            gift_icon,
            gift_route: gift.route.clone(),
            verdict,
            verdict_label,
            matched_labels,
            loves,
            likes,
            dislikes,
        })
    }
}
