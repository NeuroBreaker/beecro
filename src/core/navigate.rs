/// A single movement direction understood by the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementKey {
    W,
    A,
    S,
    D,
}
