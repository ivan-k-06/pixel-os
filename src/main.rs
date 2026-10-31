struct Position {
    x: u32,
    y: u32,
}

fn print_system_info() {
    let os_name = "Pixel OS";
    let version = "0.1.0";
    let developer_name = "Xelangel";

    println!("Hello, {}!", os_name);
    println!("Version: {}", version);
    println!("Developer: {}\n", developer_name);
}

fn show_score() {
    let mut score = 0;
    println!("Start score: {}", score);

    for round in 1..=10 {
        println!("Round {}:", round);

        score = add_score(score, 5);
        println!("Score: {}", score);

        if is_winning_score(score) {
            println!("You win!\n");
            break;
        } else {
            println!("Keep playing!\n");
        }
    }
}

fn add_score(score: u32, points: u32) -> u32 {
    score + points
}

fn is_winning_score(score: u32) -> bool {
    score >= 20
}

fn is_inside_field(position: &Position, width: u32, height: u32) -> bool {
    position.x < width && position.y < height
}

fn show_position() {
    let mut head = Position { x: 10, y: 3 };

    println!("Before: ({}, {})", head.x, head.y);
    head.x += 1;
    println!("After: ({}, {})", head.x, head.y);

    if is_inside_field(&head, 10, 8) {
        println!("Position is valid");
    } else {
        println!("Collision!");
    }
}

fn main() {
    print_system_info();
    show_score();
    show_position();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_cell_is_inside_field() {
        let position = Position { x: 9, y: 7 };

        assert!(is_inside_field(&position, 10, 8));
    }

    #[test]
    fn position_past_right_edge_is_outside() {
        let position = Position { x: 10, y: 3 };

        assert!(!is_inside_field(&position, 10, 8));
    }

    #[test]
    fn position_out_of_bounds() {
        let position = Position { x: 5, y: 8 };

        assert!(!is_inside_field(&position, 10, 8));
    }
}