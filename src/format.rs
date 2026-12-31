pub fn format_size(bytes: u64) -> String {
    format_size_base(bytes, 1024)
}

pub fn format_size_base(bytes: u64, base: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let base = if base == 1000 { 1000 } else { 1024 };
    if bytes < base {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= base as f64 && unit < UNITS.len() - 1 {
        value /= base as f64;
        unit += 1;
    }
    let text = if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    };
    text.replace('.', ",")
}

pub fn format_count(n: u64) -> String {
    let raw = n.to_string();
    let mut out = String::new();
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && (raw.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

pub fn format_pct(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "—".into();
    }
    let pct = (part as f64) * 100.0 / (whole as f64);
    if pct >= 10.0 {
        format!("{pct:.0} %")
    } else if pct >= 1.0 {
        format!("{pct:.1} %").replace('.', ",")
    } else if pct > 0.0 {
        format!("{pct:.2} %").replace('.', ",")
    } else {
        "0 %".into()
    }
}

pub fn format_duration(secs: f64) -> String {
    if secs < 10.0 {
        format!("{secs:.1} s").replace('.', ",")
    } else if secs < 60.0 {
        format!("{secs:.0} s")
    } else {
        let m = (secs / 60.0).floor() as u64;
        let s = (secs % 60.0).round() as u64;
        format!("{m} min {s} s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_binary_units() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1,00 KB");
        assert_eq!(format_size(1536), "1,50 KB");
    }
}
