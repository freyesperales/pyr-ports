//! Paleta Cold Fire (azul -> violeta). Sin naranja, sin emoji decorativo.

use ratatui::style::Color;
use ratatui::text::Span;

pub const BLUE: Color = Color::Rgb(37, 99, 235); // #2563EB
pub const VIOLET: Color = Color::Rgb(139, 92, 246); // #8B5CF6
pub const FG: Color = Color::Rgb(226, 232, 240);
pub const DIM: Color = Color::Rgb(120, 130, 150);
pub const SEL_BG: Color = Color::Rgb(46, 30, 84); // violeta profundo
pub const DANGER: Color = Color::Rgb(225, 80, 120); // magenta-rojo (no naranja)
pub const OK: Color = Color::Rgb(80, 200, 160); // teal

const A: (u8, u8, u8) = (37, 99, 235);
const B: (u8, u8, u8) = (139, 92, 246);

fn lerp(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> Color {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::Rgb(f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

/// Texto con degradé por carácter, de azul a violeta.
pub fn gradient(text: &str) -> Vec<Span<'static>> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len().max(1) as f32;
    chars
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let t = i as f32 / (n - 1.0).max(1.0);
            Span::styled(c.to_string(), ratatui::style::Style::default().fg(lerp(A, B, t)))
        })
        .collect()
}
