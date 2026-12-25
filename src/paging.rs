//! Pure pagination / virtualisation math (v0.7.0, category 5).
//!
//! Long lists (chapters / scenes / characters / world entries /
//! check results) render only one page window at a time; the page
//! state lives in the UI, the arithmetic lives here and is tested
//! against synthetic big data (2000 scenes, 500 characters, 1000
//! check results) to prove rendering is never all-at-once.

use std::ops::Range;

/// One clamped page window over a list of `total` items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageWindow {
    /// 0-based page index, clamped into range.
    pub page: usize,
    pub page_size: usize,
    pub total: usize,
    pub total_pages: usize,
    /// Item range `[start, end)` rendered on this page.
    pub start: usize,
    pub end: usize,
}

#[allow(dead_code)] // is_empty/has_prev/has_next: tested API for jump UIs
impl PageWindow {
    pub fn len(&self) -> usize {
        self.end - self.start
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn has_prev(&self) -> bool {
        self.page > 0
    }
    pub fn has_next(&self) -> bool {
        self.page + 1 < self.total_pages
    }
    /// "第 2/40 页 · 共 2000 条 · 本页 50 条"
    pub fn label(&self) -> String {
        format!("第 {}/{} 页 · 共 {} 条 · 本页 {} 条",
                self.page + 1, self.total_pages.max(1), self.total, self.len())
    }
}

/// Clamp `page` for a list of `total` items at `page_size` per page.
/// An out-of-range page (e.g. after deletions shrink the list)
/// clamps to the last page instead of showing a blank page.
pub fn page_window(total: usize, page: usize, page_size: usize) -> PageWindow {
    let page_size = page_size.max(1);
    let total_pages = if total == 0 { 0 } else { total.div_ceil(page_size) };
    let page = if total_pages == 0 { 0 } else { page.min(total_pages - 1) };
    let start = (page * page_size).min(total);
    let end = (start + page_size).min(total);
    PageWindow { page, page_size, total, total_pages, start, end }
}

/// The slice to render for `page`, plus its window. Only this slice
/// is turned into UI elements.
pub fn page_slice<'a, T>(items: &'a [T], page: usize, page_size: usize)
    -> (&'a [T], PageWindow)
{
    let win = page_window(items.len(), page, page_size);
    (&items[win.start..win.end], win)
}

/// Which page an item index falls on (jump-to-item).
#[allow(dead_code)] // tested; reserved for jump-to-item navigation
pub fn page_of_index(index: usize, page_size: usize) -> usize {
    index / page_size.max(1)
}

/// Virtual-scroll window: item indices intersecting a viewport of
/// `viewport_h` px scrolled to `scroll_px`, with `overscan` extra
/// rows on each side. Returns at most
/// `viewport_h / row_h + 2 * overscan + 1` indices regardless of
/// `total` — the bound that keeps rendering O(viewport), not O(n).
#[allow(dead_code)] // tested virtual-scroll math; UI currently pages
pub fn visible_range(
    total: usize,
    scroll_px: f32,
    row_h: f32,
    viewport_h: f32,
    overscan: usize,
) -> Range<usize> {
    if total == 0 || row_h <= 0.0 {
        return 0..0;
    }
    let first = (scroll_px.max(0.0) / row_h).floor() as usize;
    let visible = (viewport_h.max(0.0) / row_h).ceil() as usize + 1;
    let start = first.saturating_sub(overscan).min(total);
    let end = (first + visible + overscan).min(total).max(start);
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_window_clamps_and_labels() {
        let w = page_window(0, 5, 20);
        assert_eq!((w.page, w.total_pages, w.start, w.end), (0, 0, 0, 0));
        let w = page_window(2000, 999, 50);
        assert_eq!((w.page, w.total_pages, w.start, w.end), (39, 40, 1950, 2000));
        assert!(w.has_prev() && !w.has_next());
        assert_eq!(w.label(), "第 40/40 页 · 共 2000 条 · 本页 50 条");
        // page_size 0 is treated as 1, never a divide-by-zero
        assert_eq!(page_window(3, 0, 0).len(), 1);
        assert_eq!(page_of_index(1999, 50), 39);
    }

    #[test]
    fn synthetic_2000_scenes_pages_cover_all_without_overlap() {
        let scenes: Vec<String> = (0..2000).map(|i| format!("场景{i}")).collect();
        let mut seen = Vec::new();
        let mut page = 0;
        loop {
            let (slice, win) = page_slice(&scenes, page, 50);
            assert!(slice.len() <= 50, "never render more than one page");
            seen.extend(slice.iter().cloned());
            if !win.has_next() {
                break;
            }
            page += 1;
        }
        assert_eq!(page, 39);
        assert_eq!(seen, scenes, "pages partition the full list exactly");
        // deletion shrink: page 39 of a now-120-item list clamps
        let win = page_window(120, 39, 50);
        assert_eq!((win.page, win.start, win.end), (2, 100, 120));
    }

    #[test]
    fn synthetic_500_characters_and_1000_check_results() {
        let chars: Vec<usize> = (0..500).collect();
        let (slice, win) = page_slice(&chars, 0, 12);
        assert_eq!(slice.len(), 12);
        assert_eq!(win.total_pages, 42); // ceil(500/12)
        let (_, last) = page_slice(&chars, 41, 12);
        assert_eq!(last.len(), 500 - 41 * 12);

        let issues: Vec<usize> = (0..1000).collect();
        for page in 0..50 {
            let (slice, _) = page_slice(&issues, page, 20);
            assert_eq!(slice.len(), 20);
            assert_eq!(slice[0], page * 20);
        }
        let (slice, win) = page_slice(&issues, 50, 20); // past the end
        assert_eq!(win.page, 49);
        assert_eq!(slice.len(), 20);
    }

    #[test]
    fn visible_range_is_viewport_bounded_at_any_total() {
        // 2000 rows of 28px, 560px viewport, overscan 3:
        // at most 21 + 6 = 27 rows rendered, wherever scrolled.
        for scroll in [0.0, 1000.0, 30_000.0, 55_000.0, 1e9] {
            let r = visible_range(2000, scroll, 28.0, 560.0, 3);
            assert!(r.end - r.start <= 27, "scroll={scroll} range={r:?}");
            assert!(r.end <= 2000);
        }
        assert_eq!(visible_range(2000, 0.0, 28.0, 560.0, 3), 0..24);
        assert_eq!(visible_range(0, 0.0, 28.0, 560.0, 3), 0..0);
        assert_eq!(visible_range(10, 0.0, 0.0, 560.0, 3), 0..0);
        // scrolled to the very bottom: last row included, none past it
        let r = visible_range(2000, 1999.0 * 28.0, 28.0, 560.0, 3);
        assert_eq!(r.end, 2000);
        assert!(r.start < 2000);
    }
}
