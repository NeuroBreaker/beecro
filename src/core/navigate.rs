/// A single movement direction understood by the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementKey {
    W,
    A,
    S,
    D,
}

/// Walks a rectangular field in a boustrophedon (lawn-mower) pattern.
///
/// The navigator keeps an internal cell coordinate. It only ever emits a
/// vertical step when the next horizontal step would leave the field, and it
/// flips the vertical direction at the top/bottom edge. The path therefore
/// stays inside `cols x rows` forever without needing to read the screen.
pub struct FieldNavigator {
    cols: i32,
    rows: i32,
    col: i32,
    row: i32,
    horizontal: i32,
    vertical: i32,
}

impl FieldNavigator {
    pub fn new(cols: u32, rows: u32) -> Self {
        Self {
            cols: cols.max(2) as i32,
            rows: rows.max(2) as i32,
            col: 0,
            row: 0,
            horizontal: 1,
            vertical: 1,
        }
    }

    pub fn next(&mut self) -> MovementKey {
        let next_col = self.col + self.horizontal;

        if (0..self.cols).contains(&next_col) {
            self.col = next_col;
            return if self.horizontal > 0 {
                MovementKey::D
            } else {
                MovementKey::A
            };
        }

        // Reached a left/right edge: step one row forwards instead and turn
        // around. At the top or bottom edge the row direction is reversed
        // first, so the row counter can never leave [0, rows).
        let mut next_row = self.row + self.vertical;
        if !(0..self.rows).contains(&next_row) {
            self.vertical = -self.vertical;
            next_row = self.row + self.vertical;
        }

        self.row = next_row;
        self.horizontal = -self.horizontal;

        if self.vertical > 0 {
            MovementKey::W
        } else {
            MovementKey::S
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FieldNavigator, MovementKey};

    #[test]
    fn never_leaves_the_field() {
        let mut navigator = FieldNavigator::new(4, 3);
        let mut col = 0i32;
        let mut row = 0i32;
        let mut horizontal = 1i32;
        let mut vertical = 1i32;

        for _ in 0..10_000 {
            match navigator.next() {
                MovementKey::D => col += 1,
                MovementKey::A => col -= 1,
                MovementKey::W => row += 1,
                MovementKey::S => row -= 1,
            }
            assert!((0..4).contains(&col), "column left the field: {col}");
            assert!((0..3).contains(&row), "row left the field: {row}");

            // Mirror the navigator bookkeeping to double check its state.
            if col + horizontal < 0 || col + horizontal >= 4 {
                horizontal = -horizontal;
                if row + vertical < 0 || row + vertical >= 3 {
                    vertical = -vertical;
                }
            }
        }
    }

    #[test]
    fn uses_all_four_keys() {
        let mut navigator = FieldNavigator::new(3, 2);
        let mut seen = Vec::new();
        for _ in 0..8 {
            seen.push(navigator.next());
        }
        for key in [MovementKey::W, MovementKey::A, MovementKey::S, MovementKey::D] {
            assert!(seen.contains(&key), "missing {key:?} in {seen:?}");
        }
    }
}
