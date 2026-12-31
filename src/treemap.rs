#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub id: u32,
    pub rect: Rect,
}

pub fn layout(items: &[(u32, u64)], area: Rect) -> Vec<Tile> {
    let total: u64 = items.iter().map(|(_, s)| *s).sum();
    if total == 0 || area.w <= 1.0 || area.h <= 1.0 {
        return Vec::new();
    }
    let mut remaining: Vec<(u32, f64)> = items
        .iter()
        .filter(|(_, s)| *s > 0)
        .map(|(id, s)| (*id, *s as f64))
        .collect();
    remaining.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let scale = (area.w as f64 * area.h as f64) / total as f64;
    for item in &mut remaining {
        item.1 *= scale;
    }

    let mut tiles = Vec::with_capacity(remaining.len());
    let mut rect = area;
    let mut row: Vec<(u32, f64)> = Vec::new();

    while !remaining.is_empty() {
        let vertical = rect.w >= rect.h;
        let side = if vertical { rect.h } else { rect.w } as f64;
        let next = remaining[0];
        let mut trial = row.clone();
        trial.push(next);
        if row.is_empty() || worst(&trial, side) <= worst(&row, side) {
            row.push(remaining.remove(0));
        } else {
            rect = place_row(&row, rect, vertical, &mut tiles);
            row.clear();
        }
        if rect.w < 1.0 || rect.h < 1.0 {
            break;
        }
    }
    if !row.is_empty() && rect.w >= 1.0 && rect.h >= 1.0 {
        let vertical = rect.w >= rect.h;
        place_row(&row, rect, vertical, &mut tiles);
    }
    tiles
}

fn worst(row: &[(u32, f64)], side: f64) -> f64 {
    if row.is_empty() || side <= 0.0 {
        return f64::MAX;
    }
    let sum: f64 = row.iter().map(|(_, a)| *a).sum();
    let max = row.iter().map(|(_, a)| *a).fold(0.0, f64::max);
    let min = row.iter().map(|(_, a)| *a).fold(f64::MAX, f64::min);
    if min <= 0.0 || sum <= 0.0 {
        return f64::MAX;
    }
    let s2 = sum * sum;
    let side2 = side * side;
    (side2 * max / s2).max(s2 / (side2 * min))
}

fn place_row(row: &[(u32, f64)], rect: Rect, vertical: bool, tiles: &mut Vec<Tile>) -> Rect {
    let sum: f64 = row.iter().map(|(_, a)| *a).sum();
    if vertical {
        let width = if rect.h > 0.0 {
            (sum / rect.h as f64) as f32
        } else {
            0.0
        };
        let mut y = rect.y;
        for (id, area) in row {
            let h = if width > 0.0 {
                (*area / width as f64) as f32
            } else {
                0.0
            };
            tiles.push(Tile {
                id: *id,
                rect: Rect {
                    x: rect.x,
                    y,
                    w: width.max(0.0),
                    h: h.max(0.0),
                },
            });
            y += h;
        }
        Rect {
            x: rect.x + width,
            y: rect.y,
            w: (rect.w - width).max(0.0),
            h: rect.h,
        }
    } else {
        let height = if rect.w > 0.0 {
            (sum / rect.w as f64) as f32
        } else {
            0.0
        };
        let mut x = rect.x;
        for (id, area) in row {
            let w = if height > 0.0 {
                (*area / height as f64) as f32
            } else {
                0.0
            };
            tiles.push(Tile {
                id: *id,
                rect: Rect {
                    x,
                    y: rect.y,
                    w: w.max(0.0),
                    h: height.max(0.0),
                },
            });
            x += w;
        }
        Rect {
            x: rect.x,
            y: rect.y + height,
            w: rect.w,
            h: (rect.h - height).max(0.0),
        }
    }
}

pub fn color_for(name: &str, is_dir: bool) -> (f32, f32, f32) {
    let mut hash = 2166136261u32;
    for b in name.as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let hue = (hash % 360) as f32;
    let sat = if is_dir { 0.38 } else { 0.48 };
    let lit = if is_dir { 0.42 } else { 0.50 };
    hsl(hue, sat, lit)
}

fn hsl(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    (r + m, g + m, b + m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_area() {
        let tiles = layout(
            &[(1, 50), (2, 30), (3, 20)],
            Rect {
                x: 0.0,
                y: 0.0,
                w: 100.0,
                h: 100.0,
            },
        );
        assert_eq!(tiles.len(), 3);
        let area: f32 = tiles.iter().map(|t| t.rect.w * t.rect.h).sum();
        assert!((area - 10000.0).abs() < 50.0, "area {area}");
    }
}
