use std::time::Instant;

use crate::capture::{CaptureFrame, RegionAnchor};
use crate::matcher::{LookupOutcome, MatchCandidate, WikiMatcher};
use crate::ocr::{binarize_light_glyphs_bgra, resize_and_pad_bgra, WinOcr};

const CREAM_BG_BGRA: [u8; 4] = [214, 230, 235, 255];

#[derive(Clone, Copy)]
pub struct CardRegions {
    pub anchor: RegionAnchor,
    pub icon: [f32; 4],
    pub card: [f32; 4],
    pub tight: [f32; 4],
    pub pad_bg: [u8; 4],
}

pub const BACKPACK_REGIONS: CardRegions = CardRegions {
    anchor: RegionAnchor::MiddleRight,
    icon: [0.515, 0.090, 0.612, 0.275],
    card: [0.420, 0.250, 0.700, 0.510],
    tight: [0.450, 0.260, 0.670, 0.410],
    pad_bg: CREAM_BG_BGRA,
};

pub const COOKING_LIST_REGIONS: CardRegions = CardRegions {
    anchor: RegionAnchor::MiddleLeft,
    icon: [0.390, 0.100, 0.478, 0.218],
    card: [0.320, 0.220, 0.545, 0.580],
    tight: [0.330, 0.230, 0.535, 0.340],
    pad_bg: CREAM_BG_BGRA,
};

pub const EXPLORE_ITEM_REGIONS: CardRegions = CardRegions {
    anchor: RegionAnchor::MiddleLeft,
    icon: [0.375, 0.188, 0.465, 0.295],
    card: [0.315, 0.305, 0.525, 0.590],
    tight: [0.330, 0.310, 0.510, 0.420],
    pad_bg: CREAM_BG_BGRA,
};

pub const COOKING_INGREDIENT_REGIONS: CardRegions = CardRegions {
    anchor: RegionAnchor::MiddleLeft,
    icon: [0.365, 0.130, 0.468, 0.240],
    card: [0.315, 0.240, 0.535, 0.570],
    tight: [0.320, 0.245, 0.525, 0.355],
    pad_bg: CREAM_BG_BGRA,
};

pub const EXPLORE_BANNER_REGIONS: CardRegions = CardRegions {
    anchor: RegionAnchor::TopLeft,
    icon: [0.025, 0.022, 0.084, 0.124],
    card: [0.085, 0.015, 0.340, 0.120],
    tight: [0.090, 0.050, 0.330, 0.115],
    pad_bg: [184, 188, 96, 255],
};

pub fn recognize_card_multi_stage(
    frame: &CaptureFrame,
    matcher: &WikiMatcher,
    ocr: &WinOcr,
    t0: Instant,
    regions: CardRegions,
    cook_only: bool,
) -> LookupOutcome {
    let (icon_buf, iw, ih) = frame.sub_crop_anchored(regions.anchor, regions.icon);
    let icon_opt = Some((icon_buf.as_slice(), iw, ih));

    let match_ocr = |lines: &[String], ic: Option<(&[u8], u32, u32)>, ms: u64| {
        if cook_only {
            matcher.match_cook_ocr_lines_with_icon(lines, ic, ms)
        } else {
            matcher.match_ocr_lines_with_icon(lines, ic, ms)
        }
    };

    // Stage 1: native 1.0x OCR on card title + details band
    let (card_buf, cw, ch) = frame.sub_crop_anchored(regions.anchor, regions.card);
    let mut best_ocr_text = String::new();
    let mut best_outcome: Option<LookupOutcome> = None;
    let mut best_score = 0.0f32;

    if let Ok(lines) = ocr.recognize_bgra(&card_buf, cw, ch) {
        if !lines.is_empty() {
            best_ocr_text = lines.join(" | ");
        }
        let outcome = match_ocr(&lines, icon_opt, t0.elapsed().as_millis() as u64);
        let top_score = outcome.candidates.first().map(|c| c.score).unwrap_or(0.0);
        if outcome.matched && top_score >= 1.18 {
            return outcome;
        }
        if outcome.matched && top_score > best_score {
            best_score = top_score;
            best_outcome = Some(outcome);
        }
    }

    // Stage 2: resampled + padded tight title band
    let (tight_buf, tw, th) = frame.sub_crop_anchored(regions.anchor, regions.tight);
    let scale2 = if tw > 420 {
        0.5
    } else if tw > 280 {
        0.75
    } else {
        1.55
    };
    let (p2_buf, p2w, p2h) =
        resize_and_pad_bgra(&tight_buf, tw, th, scale2, 24, regions.pad_bg, false);
    if let Ok(lines2) = ocr.recognize_bgra(&p2_buf, p2w, p2h) {
        if !lines2.is_empty() && best_ocr_text.is_empty() {
            best_ocr_text = lines2.join(" | ");
        }
        let outcome2 = match_ocr(&lines2, icon_opt, t0.elapsed().as_millis() as u64);
        let top_score2 = outcome2.candidates.first().map(|c| c.score).unwrap_or(0.0);
        if outcome2.matched && top_score2 >= 1.18 {
            return outcome2;
        }
        if outcome2.matched && top_score2 > best_score {
            best_score = top_score2;
            best_outcome = Some(outcome2);
        }
    }

    // Stage 3: high-contrast dark ink binarization on pure white canvas
    let scale3 = if tw > 420 {
        0.42
    } else if tw > 280 {
        0.65
    } else {
        1.55
    };
    let (p3_buf, p3w, p3h) =
        resize_and_pad_bgra(&tight_buf, tw, th, scale3, 24, [255, 255, 255, 255], true);
    if let Ok(lines3) = ocr.recognize_bgra(&p3_buf, p3w, p3h) {
        let outcome3 = match_ocr(&lines3, icon_opt, t0.elapsed().as_millis() as u64);
        let top_score3 = outcome3.candidates.first().map(|c| c.score).unwrap_or(0.0);
        if outcome3.matched && top_score3 > best_score {
            best_outcome = Some(outcome3);
        }
    }

    if let Some(best) = best_outcome {
        return best;
    }

    // Stage 4: visual icon matching (<2ms)
    let icon_out = if cook_only {
        matcher.match_cook_icon_bgra(&icon_buf, iw, ih, &best_ocr_text, t0.elapsed().as_millis() as u64)
    } else {
        matcher.match_icon_bgra(&icon_buf, iw, ih, &best_ocr_text, t0.elapsed().as_millis() as u64)
    };
    if icon_out.matched {
        return icon_out;
    }

    LookupOutcome {
        matched: false,
        name: String::new(),
        id: None,
        kind: String::new(),
        route: None,
        ocr_text: best_ocr_text,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        candidates: Vec::new(),
        error: None,
        cooking_context: None,
        free_explore_context: None,
        gift_context: None,
    }
}

fn detect_gift_npc(
    frame: &CaptureFrame,
    matcher: &WikiMatcher,
    ocr: &WinOcr,
) -> Option<(i64, String)> {
    let (buf, w, h) = frame.sub_crop_anchored(RegionAnchor::TopLeft, [0.058, 0.014, 0.305, 0.175]);
    let scale = if w > 520 { 0.85 } else { 1.35 };
    let (bbuf, bw, bh) = binarize_light_glyphs_bgra(&buf, w, h, scale, 24, |r, g, b| {
        r >= 185 && g >= 185 && b >= 185
    });
    if let Ok(lines) = ocr.recognize_bgra(&bbuf, bw, bh) {
        if let Some(npc_id) = matcher.match_npc_gift_header(&lines) {
            return Some((npc_id, lines.join(" | ")));
        }
    }
    if let Ok(lines2) = ocr.recognize_bgra(&buf, w, h) {
        if let Some(npc_id) = matcher.match_npc_gift_header(&lines2) {
            return Some((npc_id, lines2.join(" | ")));
        }
    }
    None
}

fn build_gift_mode_outcome(
    frame: &CaptureFrame,
    matcher: &WikiMatcher,
    ocr: &WinOcr,
    t0: Instant,
    npc_id: i64,
    header_ocr: String,
) -> LookupOutcome {
    let npc = matcher.get_npc_profile(npc_id);
    let npc_name = npc.map(|n| n.name.clone()).unwrap_or_default();
    let npc_icon = npc.and_then(|n| n.icon.clone());
    let npc_route = npc
        .map(|n| n.route.clone())
        .unwrap_or_else(|| format!("/npc/{npc_id}"));

    if frame.is_backpack_card_visible() {
        let mut item_out =
            recognize_card_multi_stage(frame, matcher, ocr, t0, BACKPACK_REGIONS, false);
        let gctx = matcher.build_gift_context(
            npc_id,
            if item_out.matched { Some(&item_out) } else { None },
        );
        let verdict = gctx
            .as_ref()
            .map(|c| c.verdict.clone())
            .unwrap_or_else(|| "overview".to_string());
        let gift_q = item_out
            .id
            .map(|gid| format!("&giftId={gid}"))
            .unwrap_or_default();
        let target_route = format!("{npc_route}?section=gift&verdict={verdict}{gift_q}");

        let mut merged_cands = Vec::new();
        merged_cands.push(MatchCandidate {
            id: npc_id,
            name: npc_name.clone(),
            kind: "npc".to_string(),
            tag: "居民".to_string(),
            rank: 0,
            icon: npc_icon,
            route: format!("{npc_route}?section=gift"),
            score: 1.5,
        });
        for c in item_out.candidates.drain(..) {
            if merged_cands.iter().all(|x| x.route != c.route) {
                merged_cands.push(c);
            }
            if merged_cands.len() >= 5 {
                break;
            }
        }

        let display_name = if item_out.matched {
            format!("{npc_name} · {}", item_out.name)
        } else {
            npc_name
        };
        let combined_ocr = if item_out.ocr_text.is_empty() {
            header_ocr
        } else {
            format!("{header_ocr} || {}", item_out.ocr_text)
        };

        return LookupOutcome {
            matched: true,
            name: display_name,
            id: item_out.id.or(Some(npc_id)),
            kind: if item_out.matched {
                item_out.kind
            } else {
                "npc".to_string()
            },
            route: Some(target_route),
            ocr_text: combined_ocr,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            candidates: merged_cands,
            error: None,
            cooking_context: None,
            free_explore_context: None,
            gift_context: gctx,
        };
    }

    let gctx = matcher.build_gift_context(npc_id, None);
    let cand = MatchCandidate {
        id: npc_id,
        name: npc_name.clone(),
        kind: "npc".to_string(),
        tag: "居民".to_string(),
        rank: 0,
        icon: npc_icon,
        route: format!("{npc_route}?section=gift"),
        score: 1.5,
    };
    LookupOutcome {
        matched: true,
        name: npc_name,
        id: Some(npc_id),
        kind: "npc".to_string(),
        route: Some(format!("{npc_route}?section=gift")),
        ocr_text: header_ocr,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        candidates: vec![cand],
        error: None,
        cooking_context: None,
        free_explore_context: None,
        gift_context: gctx,
    }
}

fn detect_free_explore_cookware(frame: &CaptureFrame, ocr: &WinOcr) -> Option<String> {
    let parse_cookware = |lines: &[String]| -> Option<String> {
        let clean: String = lines.join("").chars().filter(|c| !c.is_whitespace()).collect();
        for cw in ["煮锅", "烤箱", "榨汁机"] {
            if clean.contains(cw) {
                return Some(cw.to_string());
            }
        }
        None
    };

    let (buf, w, h) = frame.sub_crop_anchored(RegionAnchor::BottomCenter, [0.605, 0.905, 0.695, 0.962]);
    if let Ok(lines) = ocr.recognize_bgra(&buf, w, h) {
        if let Some(hit) = parse_cookware(&lines) {
            return Some(hit);
        }
    }

    let inv_scale = if w > 220 { 1.0 } else { 2.0 };
    let (ibuf, iw, ih) = binarize_light_glyphs_bgra(&buf, w, h, inv_scale, 20, |r, g, _| {
        r >= 145 && g >= 165
    });
    if let Ok(lines2) = ocr.recognize_bgra(&ibuf, iw, ih) {
        if let Some(hit) = parse_cookware(&lines2) {
            return Some(hit);
        }
    }

    let (wbuf, ww, wh) = frame.sub_crop_anchored(RegionAnchor::BottomCenter, [0.57, 0.87, 0.71, 0.97]);
    if let Ok(lines3) = ocr.recognize_bgra(&wbuf, ww, wh) {
        if let Some(hit) = parse_cookware(&lines3) {
            return Some(hit);
        }
    }
    let scale4 = if ww > 240 { 0.85 } else { 1.4 };
    let (pbuf4, pw4, ph4) =
        resize_and_pad_bgra(&wbuf, ww, wh, scale4, 16, [157, 152, 64, 255], false);
    if let Ok(lines4) = ocr.recognize_bgra(&pbuf4, pw4, ph4) {
        if let Some(hit) = parse_cookware(&lines4) {
            return Some(hit);
        }
    }
    None
}

pub fn recognize_frame_multi_mode(
    frame: &CaptureFrame,
    matcher: &WikiMatcher,
    ocr: &WinOcr,
    t0: Instant,
) -> LookupOutcome {
    // 0. NPC Gift mode (top-left "赠礼：<NPC名>" + right item drawer; supports idle & expanded card)
    if frame.is_right_drawer_open() && !frame.is_explore_banner() {
        if let Some((npc_id, header_ocr)) = detect_gift_npc(frame, matcher, ocr) {
            return build_gift_mode_outcome(frame, matcher, ocr, t0, npc_id, header_ocr);
        }
    }

    // 1. Backpack selected card
    if frame.is_backpack_card_visible() {
        return recognize_card_multi_stage(frame, matcher, ocr, t0, BACKPACK_REGIONS, false);
    }

    // 2. Explore-cooking mode (top-left teal "探索菜肴" banner)
    if frame.is_explore_banner() {
        let mut dish_out =
            recognize_card_multi_stage(frame, matcher, ocr, t0, EXPLORE_BANNER_REGIONS, true);
        let dish_recipe = if dish_out.matched {
            matcher.find_cook_recipe_for_outcome(&dish_out)
        } else {
            None
        };

        if frame.is_explore_item_card_visible() {
            let mut item_out =
                recognize_card_multi_stage(frame, matcher, ocr, t0, EXPLORE_ITEM_REGIONS, false);
            if let Some(recipe) = dish_recipe {
                let ctx = matcher.build_cooking_context(
                    "cooking_explore_item",
                    recipe,
                    if item_out.matched { Some(&item_out) } else { None },
                );
                item_out.cooking_context = Some(ctx);
            } else if !dish_out.ocr_text.is_empty() {
                item_out.error = Some(format!("未匹配到探索菜肴（{}）", dish_out.ocr_text));
            }
            item_out.elapsed_ms = t0.elapsed().as_millis() as u64;
            return item_out;
        }

        if let Some(recipe) = dish_recipe {
            dish_out.cooking_context =
                Some(matcher.build_cooking_context("cooking_explore_dish", recipe, None));
        }
        dish_out.elapsed_ms = t0.elapsed().as_millis() as u64;
        return dish_out;
    }

    // 3. Cooking UI card: Cooking List dish OR Free-Explore Ingredient OR Known-Dish Ingredient Switch
    if frame.is_cooking_card_visible() {
        if frame.is_cooking_list_header() {
            let mut dish_out =
                recognize_card_multi_stage(frame, matcher, ocr, t0, COOKING_LIST_REGIONS, true);
            if dish_out.matched {
                if let Some(recipe) = matcher.find_cook_recipe_for_outcome(&dish_out) {
                    dish_out.cooking_context =
                        Some(matcher.build_cooking_context("cooking_list", recipe, None));
                }
            }
            dish_out.elapsed_ms = t0.elapsed().as_millis() as u64;
            return dish_out;
        } else {
            let mut item_out = recognize_card_multi_stage(
                frame,
                matcher,
                ocr,
                t0,
                COOKING_INGREDIENT_REGIONS,
                false,
            );
            if frame.is_free_explore_cooking() {
                if item_out.matched {
                    let slot_count = frame.count_free_explore_slots();
                    let cookware = detect_free_explore_cookware(frame, ocr);
                    item_out.free_explore_context =
                        matcher.build_free_explore_context(&item_out, slot_count, cookware);
                }
            } else if item_out.matched
                && (item_out.ocr_text.contains("熟") && item_out.ocr_text.contains("练")
                    || item_out.ocr_text.contains("力 气"))
            {
                if let Some(recipe) = matcher.find_cook_recipe_for_outcome(&item_out) {
                    item_out.cooking_context =
                        Some(matcher.build_cooking_context("cooking_list", recipe, None));
                }
            }
            item_out.elapsed_ms = t0.elapsed().as_millis() as u64;
            return item_out;
        }
    }

    // 4. Fallback: check gift header if right drawer wasn't visible (e.g. expanded preference panel)
    if let Some((npc_id, header_ocr)) = detect_gift_npc(frame, matcher, ocr) {
        return build_gift_mode_outcome(frame, matcher, ocr, t0, npc_id, header_ocr);
    }

    LookupOutcome {
        matched: false,
        name: String::new(),
        id: None,
        kind: String::new(),
        route: None,
        ocr_text: String::new(),
        elapsed_ms: t0.elapsed().as_millis() as u64,
        candidates: Vec::new(),
        error: Some(
            "未检测到选中卡片（请先点选物品、菜肴、探索菜肴或打开居民送礼界面后再触发快捷键）"
                .into(),
        ),
        cooking_context: None,
        free_explore_context: None,
        gift_context: None,
    }
}
