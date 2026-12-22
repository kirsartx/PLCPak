use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

const HEX: &str = include_str!("../assets/banner.hex");
pub const COLUMNS: usize = 26;
pub const PIXEL_ROWS: usize = 32;

pub fn rgb() -> Vec<u8> {
    HEX.trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap_or("00"), 16).unwrap_or(0))
        .collect()
}

pub fn lines(stride: usize) -> Vec<Line<'static>> {
    let rgb = rgb();
    let stride = stride.max(1);
    (0..PIXEL_ROWS / 2)
        .step_by(stride)
        .map(|row| {
            let spans: Vec<Span<'static>> = (0..COLUMNS)
                .map(|x| {
                    let top = ((row * 2) * COLUMNS + x) * 3;
                    let bottom = ((row * 2 + 1) * COLUMNS + x) * 3;
                    Span::styled(
                        "▀",
                        Style::default()
                            .fg(Color::Rgb(rgb[top], rgb[top + 1], rgb[top + 2]))
                            .bg(Color::Rgb(rgb[bottom], rgb[bottom + 1], rgb[bottom + 2])),
                    )
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

pub fn print_ansi(side: &[String]) {
    let rgb = rgb();
    for row in 0..PIXEL_ROWS / 2 {
        let mut line = String::new();
        for x in 0..COLUMNS {
            let t = ((row * 2) * COLUMNS + x) * 3;
            let b = ((row * 2 + 1) * COLUMNS + x) * 3;
            line.push_str(&format!(
                "\x1b[38;2;{};{};{}m\x1b[48;2;{};{};{}m▀",
                rgb[t],
                rgb[t + 1],
                rgb[t + 2],
                rgb[b],
                rgb[b + 1],
                rgb[b + 2]
            ));
        }
        line.push_str("\x1b[0m");
        if let Some(text) = side.get(row / 2).filter(|_| row % 2 == 0) {
            line.push_str("  ");
            line.push_str(text);
        }
        println!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_table_has_expected_size() {
        assert_eq!(rgb().len(), COLUMNS * PIXEL_ROWS * 3);
    }

    #[test]
    fn full_banner_has_16_rows_of_26_cells() {
        let lines = lines(1);
        assert_eq!(lines.len(), PIXEL_ROWS / 2);
        assert!(lines.iter().all(|l| l.spans.len() == COLUMNS));
        assert_eq!(super::lines(2).len(), PIXEL_ROWS / 4);
    }
}
