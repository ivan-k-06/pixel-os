#![no_std]
//! Device-independent game rules; runs unchanged in host tests and bare metal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}
impl Direction {
    pub fn opposite(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Up, Self::Down)
                | (Self::Down, Self::Up)
                | (Self::Left, Self::Right)
                | (Self::Right, Self::Left)
        )
    }
    pub fn delta(self) -> Point {
        match self {
            Self::Up => Point { x: 0, y: -1 },
            Self::Down => Point { x: 0, y: 1 },
            Self::Left => Point { x: -1, y: 0 },
            Self::Right => Point { x: 1, y: 0 },
        }
    }
}
pub const COLS: i32 = 30;
pub const ROWS: i32 = 20;
pub const CAPACITY: usize = (COLS * ROWS) as usize;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Moved,
    Ate,
    Dead,
    Won,
}
pub struct Snake {
    pub body: [Point; CAPACITY],
    pub len: usize,
    pub food: Point,
    pub direction: Direction,
    pending: Direction,
    turned: bool,
    pub alive: bool,
    pub score: u32,
    seed: u32,
}
impl Snake {
    pub fn new(seed: u32) -> Self {
        let mut s = Self {
            body: [Point { x: 0, y: 0 }; CAPACITY],
            len: 3,
            food: Point { x: 20, y: 10 },
            direction: Direction::Right,
            pending: Direction::Right,
            turned: false,
            alive: true,
            score: 0,
            seed,
        };
        s.body[0] = Point { x: 10, y: 10 };
        s.body[1] = Point { x: 9, y: 10 };
        s.body[2] = Point { x: 8, y: 10 };
        s
    }
    pub fn turn(&mut self, d: Direction) {
        if !self.turned && d != self.direction && !self.direction.opposite(d) {
            self.pending = d;
            self.turned = true;
        }
    }
    fn spawn_food(&mut self) {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let start = self.seed as usize % CAPACITY;
        for offset in 0..CAPACITY {
            let n = (start + offset) % CAPACITY;
            let p = Point {
                x: n as i32 % COLS,
                y: n as i32 / COLS,
            };
            if !self.body[..self.len].contains(&p) {
                self.food = p;
                return;
            }
        }
    }
    pub fn tick(&mut self) -> Step {
        if !self.alive {
            return Step::Dead;
        }
        self.direction = self.pending;
        self.turned = false;
        let d = self.direction.delta();
        let h = Point {
            x: self.body[0].x + d.x,
            y: self.body[0].y + d.y,
        };
        let eating = h == self.food;
        let occupied = if eating { self.len } else { self.len - 1 };
        if h.x < 0 || h.y < 0 || h.x >= COLS || h.y >= ROWS || self.body[..occupied].contains(&h) {
            self.alive = false;
            return Step::Dead;
        }
        if eating {
            self.len += 1;
            self.score += 10;
        }
        for i in (1..self.len).rev() {
            self.body[i] = self.body[i - 1]
        }
        self.body[0] = h;
        if self.len == CAPACITY {
            self.alive = false;
            return Step::Won;
        }
        if eating {
            self.spawn_food();
            Step::Ate
        } else {
            Step::Moved
        }
    }
}

pub struct Pong {
    pub x: i32,
    pub y: i32,
    pub vx: i32,
    pub vy: i32,
    pub player: i32,
    pub cpu: i32,
    pub left: u32,
    pub right: u32,
}
impl Default for Pong {
    fn default() -> Self {
        Self::new()
    }
}
impl Pong {
    pub fn new() -> Self {
        Self {
            x: 300,
            y: 180,
            vx: 4,
            vy: 3,
            player: 145,
            cpu: 145,
            left: 0,
            right: 0,
        }
    }
    pub fn move_player(&mut self, delta: i32) {
        self.player = (self.player + delta).clamp(0, 290);
    }
    pub fn tick(&mut self) {
        self.cpu = (self.cpu + (self.y - (self.cpu + 35)).clamp(-3, 3)).clamp(0, 290);
        self.x += self.vx;
        self.y += self.vy;
        if self.y <= 0 {
            self.y = 0;
            self.vy = self.vy.abs()
        }
        if self.y >= 350 {
            self.y = 350;
            self.vy = -self.vy.abs()
        }
        if self.vx < 0
            && self.x <= 24
            && self.x >= 12
            && self.y + 10 >= self.player
            && self.y <= self.player + 70
        {
            self.x = 24;
            self.vx = self.vx.abs();
        }
        if self.vx > 0
            && self.x >= 566
            && self.x <= 578
            && self.y + 10 >= self.cpu
            && self.y <= self.cpu + 70
        {
            self.x = 566;
            self.vx = -self.vx.abs();
        }
        if self.x < 0 {
            self.right += 1;
            self.serve(4)
        } else if self.x > 590 {
            self.left += 1;
            self.serve(-4)
        }
    }
    fn serve(&mut self, v: i32) {
        self.x = 300;
        self.y = 180;
        self.vx = v;
        self.vy = 3;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snake_moves() {
        let mut s = Snake::new(1);
        assert_eq!(s.tick(), Step::Moved);
        assert_eq!(s.body[0], Point { x: 11, y: 10 });
        assert_eq!(s.len, 3);
    }
    #[test]
    fn reverse_rejected() {
        let mut s = Snake::new(1);
        s.turn(Direction::Left);
        s.tick();
        assert_eq!(s.direction, Direction::Right);
    }
    #[test]
    fn only_one_turn_per_tick() {
        let mut s = Snake::new(1);
        s.turn(Direction::Up);
        s.turn(Direction::Left);
        s.tick();
        assert_eq!(s.direction, Direction::Up);
    }
    #[test]
    fn wall_collision() {
        let mut s = Snake::new(1);
        s.body[0].x = COLS - 1;
        assert_eq!(s.tick(), Step::Dead);
        assert!(!s.alive);
    }
    #[test]
    fn eat_grows_and_food_is_free() {
        let mut s = Snake::new(1);
        s.food = Point { x: 11, y: 10 };
        assert_eq!(s.tick(), Step::Ate);
        assert_eq!(s.len, 4);
        assert_eq!(s.score, 10);
        assert!(!s.body[..s.len].contains(&s.food));
    }
    #[test]
    fn self_collision() {
        let mut s = Snake::new(1);
        s.body[1] = Point { x: 11, y: 10 };
        assert_eq!(s.tick(), Step::Dead);
    }
    #[test]
    fn vacated_tail_is_safe() {
        let mut s = Snake::new(1);
        s.body[2] = Point { x: 11, y: 10 };
        assert_eq!(s.tick(), Step::Moved);
    }
    #[test]
    fn full_board_wins() {
        let mut s = Snake::new(1);
        s.len = CAPACITY - 1;
        let mut n = 0;
        for y in 0..ROWS {
            for x in 0..COLS {
                if x == 1 && y == 0 {
                    continue;
                }
                s.body[n] = Point { x, y };
                n += 1;
            }
        }
        s.food = Point { x: 1, y: 0 };
        assert_eq!(s.tick(), Step::Won);
        assert_eq!(s.len, CAPACITY);
    }
    #[test]
    fn pong_paddle_clamped() {
        let mut p = Pong::new();
        p.move_player(-999);
        assert_eq!(p.player, 0);
        p.move_player(999);
        assert_eq!(p.player, 290);
    }
    #[test]
    fn pong_wall_reflects() {
        let mut p = Pong::new();
        p.y = 0;
        p.vy = -3;
        p.tick();
        assert!(p.vy > 0);
    }
    #[test]
    fn pong_scores_and_resets() {
        let mut p = Pong::new();
        p.x = 590;
        p.vx = 4;
        p.tick();
        assert_eq!(p.left, 1);
        assert_eq!(p.x, 300);
    }
    #[test]
    fn pong_paddle_reflects() {
        let mut p = Pong::new();
        p.x = 26;
        p.y = 160;
        p.vx = -4;
        p.tick();
        assert!(p.vx > 0);
    }
}
