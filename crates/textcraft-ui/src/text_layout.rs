//! Visual row indexing without shaping the document. Only visible rows become galleys.

use egui::{Context, FontId, Ui};
use std::{collections::HashMap, sync::Arc};
use textcraft_core::{Document, TextRope, document::EditDelta};

#[cfg(test)]
#[path = "text_layout_tests.rs"]
mod tests;

const TILE_CHARS: usize = 256;

#[derive(Clone, Copy, Debug)]
pub(super) struct Tile {
    pub start: usize,
    pub x: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub start: usize,
    pub end: usize,
    pub next: usize,
    pub width: f32,
    pub tiles: Option<Arc<[Tile]>>,
}

impl Row {
    fn shifted(&self, removed: usize, inserted: usize) -> Self {
        let shift = |position: usize| position - removed + inserted;
        Self {
            start: shift(self.start),
            end: shift(self.end),
            next: shift(self.next),
            width: self.width,
            tiles: self.tiles.as_ref().map(|tiles| {
                tiles
                    .iter()
                    .map(|tile| Tile {
                        start: shift(tile.start),
                        x: tile.x,
                    })
                    .collect()
            }),
        }
    }

    pub fn visible_range(&self, left: f32, right: f32) -> (std::ops::Range<usize>, f32) {
        let Some(tiles) = &self.tiles else {
            return (self.start..self.end, 0.);
        };
        let first = tiles
            .partition_point(|tile| tile.x < left)
            .saturating_sub(1);
        let last = tiles
            .partition_point(|tile| tile.x <= right)
            .saturating_add(1);
        let start = tiles.get(first).copied().unwrap_or(Tile {
            start: self.start,
            x: 0.,
        });
        let end = tiles.get(last).map_or(self.end, |tile| tile.start);
        (start.start..end.min(start.start + 4096), start.x)
    }
}

struct Metrics {
    context: Context,
    font: FontId,
    ascii: [f32; 128],
    other: HashMap<char, f32>,
}

impl Metrics {
    fn new(ui: &Ui, font: &FontId) -> Self {
        let mut ascii = [0.; 128];
        ui.fonts_mut(|fonts| {
            for code in 32_u8..127 {
                ascii[usize::from(code)] = fonts.glyph_width(font, char::from(code));
            }
        });
        ascii[usize::from(b'\t')] = ascii[usize::from(b' ')] * 4.;
        Self {
            context: ui.ctx().clone(),
            font: font.clone(),
            ascii,
            other: HashMap::new(),
        }
    }

    fn width(&mut self, character: char) -> f32 {
        if character.is_ascii() {
            return self.ascii[character as usize];
        }
        *self.other.entry(character).or_insert_with(|| {
            self.context
                .fonts_mut(|fonts| fonts.glyph_width(&self.font, character))
        })
    }

    fn measure(&mut self, text: impl Iterator<Item = char>) -> f32 {
        text.map(|c| self.width(c)).sum()
    }
}

#[derive(Default)]
pub(super) struct LayoutIndex {
    pub rows: Vec<Row>,
    pub row_height: f32,
    pub max_width: f32,
    identity: u64,
    revision: u64,
    wrap_width: f32,
    metrics: Option<Metrics>,
    snapshot: Option<TextRope>,
    #[cfg(test)]
    pub scanned_chars: usize,
}

impl LayoutIndex {
    pub fn row_at(&self, position: usize) -> usize {
        self.rows
            .partition_point(|row| row.start <= position)
            .saturating_sub(1)
    }

    pub fn ensure(&mut self, document: &Document, ui: &Ui, font: &FontId, wrap_width: f32) {
        let same_font = self
            .metrics
            .as_ref()
            .is_some_and(|metrics| metrics.font == *font);
        let same_layout =
            same_font && self.wrap_width == wrap_width && self.identity == document.identity();
        if same_layout && self.revision == document.revision() {
            return;
        }
        let mut metrics = if same_font {
            self.metrics
                .take()
                .unwrap_or_else(|| Metrics::new(ui, font))
        } else {
            Metrics::new(ui, font)
        };
        self.row_height = ui.fonts_mut(|fonts| fonts.row_height(font)).ceil().max(1.);
        #[cfg(test)]
        {
            self.scanned_chars = 0;
        }
        if same_layout
            && document.revision() == self.revision.wrapping_add(1)
            && let Some(delta) = document.last_change()
        {
            if !(wrap_width.is_infinite() && self.patch_unwrapped(document, delta, &mut metrics)) {
                self.reflow(document, Some(delta), wrap_width, &mut metrics);
            }
        } else {
            self.reflow(document, None, wrap_width, &mut metrics);
        }
        self.max_width = self.rows.iter().map(|row| row.width).fold(0., f32::max);
        self.identity = document.identity();
        self.revision = document.revision();
        self.wrap_width = wrap_width;
        self.snapshot = Some(document.text().clone());
        self.metrics = Some(metrics);
    }

    fn reflow(
        &mut self,
        document: &Document,
        delta: Option<EditDelta>,
        width: f32,
        metrics: &mut Metrics,
    ) {
        let first = delta.map_or(0, |delta| self.row_at(delta.start).saturating_sub(1));
        let mut position = self
            .rows
            .get(first)
            .filter(|_| delta.is_some())
            .map_or(0, |row| row.start);
        let mut rows = Vec::with_capacity(self.rows.len().max(16));
        if delta.is_some() {
            rows.extend(self.rows[..first].iter().cloned());
        }
        let text = document.text();
        loop {
            let row = scan_row(text, position, width, metrics);
            #[cfg(test)]
            {
                self.scanned_chars += row.next - position;
            }
            let next = row.next;
            let eof = next == text.len_chars() && (row.end == next || position == next);
            rows.push(row);
            if eof {
                break;
            }
            if let Some(delta) = delta
                && next >= delta.start + delta.inserted
            {
                let old = next - delta.inserted + delta.removed;
                if old >= delta.start + delta.removed
                    && let Ok(index) = self.rows.binary_search_by_key(&old, |row| row.start)
                    && index > first
                    && next > position
                {
                    rows.extend(
                        self.rows[index..]
                            .iter()
                            .map(|row| row.shifted(delta.removed, delta.inserted)),
                    );
                    break;
                }
            }
            position = next;
        }
        self.rows = rows;
    }

    fn patch_unwrapped(
        &mut self,
        document: &Document,
        delta: EditDelta,
        metrics: &mut Metrics,
    ) -> bool {
        let Some(previous) = self.snapshot.as_ref() else {
            return false;
        };
        let index = self.row_at(delta.start);
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        if delta.start + delta.removed > row.end {
            return false;
        }
        let inserted = document
            .text()
            .slice(delta.start..delta.start + delta.inserted);
        let removed = previous.slice(delta.start..delta.start + delta.removed);
        if inserted.chars().any(|c| c == '\n') || removed.chars().any(|c| c == '\n') {
            return false;
        }
        let difference = metrics.measure(inserted.chars()) - metrics.measure(removed.chars());
        let mut updated = row.clone();
        updated.end = updated.end - delta.removed + delta.inserted;
        updated.next = updated.next - delta.removed + delta.inserted;
        updated.width = (updated.width + difference).max(0.);
        let old_tiles = row.tiles.as_deref().unwrap_or(&[]);
        let first = old_tiles
            .partition_point(|tile| tile.start <= delta.start)
            .saturating_sub(1);
        let last = old_tiles
            .partition_point(|tile| tile.start < delta.start + delta.removed)
            .max(first + 1)
            .min(old_tiles.len());
        let start = old_tiles.get(first).copied().unwrap_or(Tile {
            start: row.start,
            x: 0.,
        });
        let end = old_tiles.get(last).map_or(updated.end, |tile| {
            tile.start - delta.removed + delta.inserted
        });
        let mut tiles: Vec<_> = old_tiles[..first].to_vec();
        let mut x = start.x;
        for (offset, character) in document.text().slice(start.start..end).chars().enumerate() {
            if offset.is_multiple_of(TILE_CHARS) {
                tiles.push(Tile {
                    start: start.start + offset,
                    x,
                });
            }
            x += metrics.width(character);
        }
        tiles.extend(old_tiles[last..].iter().map(|tile| Tile {
            start: tile.start - delta.removed + delta.inserted,
            x: tile.x + difference,
        }));
        updated.tiles = if updated.end - updated.start > TILE_CHARS {
            Some(tiles.into())
        } else {
            None
        };
        self.rows[index] = updated;
        for row in self.rows.iter_mut().skip(index + 1) {
            *row = row.shifted(delta.removed, delta.inserted);
        }
        true
    }
}

fn scan_row(text: &TextRope, start: usize, max_width: f32, metrics: &mut Metrics) -> Row {
    let mut position = start;
    let mut x = 0.;
    let mut last_break = None;
    let mut tiles = Vec::new();
    for character in text.chars_at(start) {
        if character == '\n' {
            let end = if position > start && text.get_char(position - 1) == Some('\r') {
                position - 1
            } else {
                position
            };
            return Row {
                start,
                end,
                next: position + 1,
                width: x,
                tiles: if tiles.is_empty() {
                    None
                } else {
                    Some(tiles.into())
                },
            };
        }
        let advance = metrics.width(character);
        if x + advance > max_width && position > start {
            let (end, width) = last_break
                .filter(|(end, _)| *end > start)
                .unwrap_or((position, x));
            return Row {
                start,
                end,
                next: end,
                width,
                tiles: None,
            };
        }
        if position > start && (position - start).is_multiple_of(TILE_CHARS) {
            if tiles.is_empty() {
                tiles.push(Tile { start, x: 0. });
            }
            tiles.push(Tile { start: position, x });
        }
        x += advance;
        position += 1;
        if character.is_whitespace() || character == '-' {
            last_break = Some((position, x));
        }
    }
    Row {
        start,
        end: position,
        next: position,
        width: x,
        tiles: if tiles.is_empty() {
            None
        } else {
            Some(tiles.into())
        },
    }
}
