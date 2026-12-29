//! Resolve the saved edge-relative grid for the current output without
//! rewriting the layout when a smaller display is attached.
use super::{pin_rows, side, Pos};
use crate::pins::Cell;
use std::collections::HashSet;

pub(super) struct Grid {
    pub track: crate::placement::Track,
    clip: bool,
    pub rows: usize,
    pub page: usize,
    pages: Vec<usize>,
    cells: Vec<Cell>,
}

impl Grid {
    #[cfg(test)]
    pub fn new(x: i32, columns: usize, room: i32, saved: &[Cell], page: usize) -> Self {
        Self::on_track(
            crate::placement::Track {
                edge: crate::placement::Edge::Right,
                base: (x, 12).into(),
                offset: 0,
                gap: 0,
                length: room,
                columns,
            },
            room,
            saved,
            page,
        )
    }
    pub fn on_track(
        track: crate::placement::Track,
        room: i32,
        saved: &[Cell],
        page: usize,
    ) -> Self {
        Self::build(track, room, saved, page, false)
    }
    pub fn clip(track: crate::placement::Track, saved: &[Cell], page: usize) -> Self {
        Self::build(track, track.length, saved, page, true)
    }
    fn build(
        track: crate::placement::Track,
        room: i32,
        saved: &[Cell],
        page: usize,
        clip: bool,
    ) -> Self {
        let columns = track.columns;
        let mut cells = saved.to_vec();
        let mut right: HashSet<_> = saved.iter().filter(|c| c.col == 0).map(|c| c.row).collect();
        let mut row = usize::from(clip);
        for c in &mut cells {
            if c.owner().is_none() && c.col >= columns {
                while !right.insert(row) {
                    row += 1;
                }
                *c = Cell::new(0, row);
            }
        }
        let depth = cells
            .iter()
            .filter(|c| c.owner().is_none())
            .map(|c| c.row + 1)
            .max()
            .unwrap_or(0);
        let rows = if track.edge == crate::placement::Edge::Bottom {
            super::capacity(room, depth)
        } else {
            pin_rows(room, depth)
        };
        // Repeat the Clip head on every page. Keep the extra row out of saved coordinates.
        let rows = rows.max(if clip { 2 } else { 1 });
        if clip {
            for c in &mut cells {
                if c.owner().is_some() {
                    continue;
                }
                c.row += c.row.saturating_sub(1) / (rows - 1);
            }
        }
        let mut pages: Vec<_> = cells
            .iter()
            .filter(|c| c.owner().is_none())
            .map(|c| c.row / rows)
            .collect();
        pages.sort_unstable();
        pages.dedup();
        if pages.is_empty() {
            pages.push(0);
        }
        Self {
            track,
            clip,
            rows,
            page: page % pages.len(),
            pages,
            cells,
        }
    }
    pub fn pages(&self) -> usize {
        self.pages.len()
    }
    pub fn page_of(&self, i: usize) -> usize {
        if let Some(owner) = self.cells[i].owner() {
            return self.page_of(owner);
        }
        self.pages
            .binary_search(&(self.cells[i].row / self.rows))
            .unwrap()
    }
    fn origin(&self, c: Cell) -> Pos {
        self.track
            .pos((c.row % self.rows) as i32 * side(), c.col as i32)
    }
    pub fn extent(&self) -> i32 {
        if self.pages() > 1 {
            return self.rows as i32 * side()
                + if self.track.edge == crate::placement::Edge::Bottom {
                    side()
                } else {
                    super::H
                };
        }
        self.cells
            .iter()
            .filter(|c| c.owner().is_none())
            .map(|c| (c.row % self.rows + 1) as i32 * side())
            .max()
            .unwrap_or(0)
    }
    pub fn position(&self, i: usize) -> Option<Pos> {
        let c = self.cells[i];
        (c.owner().is_none() && c.row / self.rows == self.pages[self.page]).then(|| self.origin(c))
    }
    fn projected(&self, p: Pos) -> Option<Cell> {
        let (along, depth) = self.track.local(p);
        if along < 0 || depth < 0 {
            return None;
        }
        let col = (depth / side()) as usize;
        let row = (along / side()) as usize;
        (col < self.track.columns
            && !(self.clip && row == 0 && (col == 0 || self.pages[self.page] > 0))
            && row < self.rows
            && (row as i32 + 1) * side() + self.track.offset <= self.track.length)
            .then(|| Cell::new(col, self.pages[self.page] * self.rows + row))
    }
    pub fn cell(&self, p: Pos) -> Option<Cell> {
        let mut c = self.projected(p)?;
        if self.clip {
            c.row -= self.pages[self.page];
        }
        Some(c)
    }
    pub fn occupied(&self, p: Pos) -> Option<usize> {
        let cell = self.projected(p)?;
        self.cells.iter().position(|&c| c == cell)
    }
    pub fn free(&self) -> Option<Pos> {
        (usize::from(self.clip)
            ..self
                .rows
                .min(((self.track.length - self.track.offset).max(0) / side()) as usize))
            .map(|r| Cell::new(0, self.pages[self.page] * self.rows + r))
            .find(|c| !self.cells.contains(c))
            .map(|c| self.origin(c))
    }
    pub fn snap(&self, p: Pos, moving: bool) -> Option<Pos> {
        let (along, depth) = self.track.local(p);
        if self.clip && (0..side()).contains(&along) && (0..side()).contains(&depth) {
            return (!moving).then(|| self.free().unwrap_or_else(|| self.track.pos(0, 0)));
        }
        let c = self.projected(p)?;
        if self.cells.contains(&c) {
            // An existing pin dropped on another pin uses the normal reorder path.
            return (!moving).then(|| self.free().unwrap_or_else(|| self.origin(c)));
        }
        let near = self.cells.iter().any(|n| {
            n.owner().is_none()
                && n.row / self.rows == self.pages[self.page]
                && n.col.abs_diff(c.col) + n.row.abs_diff(c.row) == 1
        });
        (near
            || self.clip && c.col + c.row % self.rows == 1
            || c.col == 0 && (c.row % self.rows == 0 || self.free() == Some(self.origin(c))))
        .then(|| self.origin(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clip_head_and_page_coordinates() {
        let t = Grid::new(400, 4, 250, &[], 0).track;
        let saved = [
            Cell::new(1, 0),
            Cell::new(0, 1),
            Cell::new(0, 3),
            Cell::new(2, 4),
        ];
        for (i, c) in saved.iter().enumerate() {
            let g = Grid::clip(t, &saved, usize::from(i >= 2));
            assert_eq!(g.pages(), 2);
            assert_eq!(g.cell(t.pos(0, 0)), None);
            let p = g.position(i).unwrap();
            assert_eq!(g.cell(p), Some(*c));
            assert_eq!(g.occupied(p), Some(i));
        }
    }
    #[test]
    fn bottom_page_and_shifted_drops_fit() {
        let mut track = Grid::new(0, 2, 250, &[], 0).track;
        track.edge = crate::placement::Edge::Bottom;
        let page = Grid::on_track(track, 250, &[Cell::new(0, 0), Cell::new(0, 3)], 0);
        assert_eq!(page.pages(), 2);
        assert_eq!(page.extent(), 3 * side());
        track.offset = 180;
        let shifted = Grid::on_track(track, 250, &[Cell::new(0, 0)], 0);
        assert!(shifted.free().is_none());
        assert!(shifted.cell(track.pos(side(), 0)).is_none());
    }
    #[test]
    fn branch_and_gap() {
        let grid = Grid::new(
            400,
            4,
            300,
            &[Cell::new(0, 0), Cell::new(1, 0), Cell::new(2, 0)],
            0,
        );
        assert_eq!(grid.snap((290, 110).into(), false), Some((264, 80).into()));
        assert!(grid.snap((220, 110).into(), false).is_none());
        assert!(grid.snap((98, 40).into(), false).is_none());
        assert!(grid.snap((430, 40).into(), true).is_none());
        let gap = Grid::new(400, 4, 300, &[Cell::new(0, 0), Cell::new(2, 0)], 0);
        assert_eq!(gap.position(1), grid.position(2));
        assert_eq!(gap.snap((360, 40).into(), true), Some((332, 12).into()));
    }
    #[test]
    fn pages_and_small_output() {
        let cells = [
            Cell::new(0, 0),
            Cell::new(0, 1),
            Cell::new(0, 2),
            Cell::new(3, 0),
        ];
        let narrow = Grid::new(400, 2, 170, &cells, 0);
        assert_eq!(narrow.pages(), 2);
        assert_eq!(narrow.page_of(3), 1);
        assert!(narrow.cell((430, 150).into()).is_none());
        assert_eq!(narrow.free(), None);
        let wide = Grid::new(400, 4, 300, &cells, 0);
        assert_eq!(wide.position(3), Some((196, 12).into()));
    }
}
