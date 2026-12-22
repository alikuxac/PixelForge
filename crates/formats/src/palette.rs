use anyhow::{Context, Result, ensure};
use pixelforge_engine::Rgba;

pub const MAX_PALETTE_COLORS: usize = 256;

pub fn import_palette(text: &str, extension: &str) -> Result<Vec<Rgba>> {
    match extension.to_ascii_lowercase().as_str() {
        "gpl" => parse_gpl(text),
        "hex" => parse_hex(text),
        "pal" => parse_pal(text),
        other => anyhow::bail!("Unsupported palette format: .{other}"),
    }
}

pub fn export_palette(colors: &[Rgba], extension: &str) -> Result<String> {
    ensure!(
        colors.len() <= MAX_PALETTE_COLORS,
        "A palette holds at most {MAX_PALETTE_COLORS} colors"
    );
    match extension.to_ascii_lowercase().as_str() {
        "gpl" => Ok(write_gpl(colors)),
        "hex" => Ok(write_hex(colors)),
        "pal" => Ok(write_pal(colors)),
        other => anyhow::bail!("Unsupported palette format: .{other}"),
    }
}

fn push_unique(colors: &mut Vec<Rgba>, color: Rgba) -> Result<()> {
    if colors.contains(&color) {
        return Ok(());
    }
    ensure!(
        colors.len() < MAX_PALETTE_COLORS,
        "Palette exceeds {MAX_PALETTE_COLORS} colors"
    );
    colors.push(color);
    Ok(())
}

fn parse_gpl(text: &str) -> Result<Vec<Rgba>> {
    let mut colors = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("gimp palette")
            || lower.starts_with("name:")
            || lower.starts_with("columns:")
        {
            continue;
        }
        let mut parts = line.split_whitespace();
        let red = parts.next().context("Missing red channel")?;
        let green = parts.next().context("Missing green channel")?;
        let blue = parts.next().context("Missing blue channel")?;
        let channel = |value: &str| -> Result<u8> {
            let parsed: u32 = value
                .parse()
                .with_context(|| format!("Invalid channel on line {}", number + 1))?;
            ensure!(parsed <= 255, "Channel above 255 on line {}", number + 1);
            Ok(parsed as u8)
        };
        push_unique(
            &mut colors,
            [channel(red)?, channel(green)?, channel(blue)?, 255],
        )?;
    }
    ensure!(!colors.is_empty(), "The palette file has no colors");
    Ok(colors)
}

fn parse_hex(text: &str) -> Result<Vec<Rgba>> {
    let mut colors = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim().trim_start_matches('#');
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        ensure!(
            matches!(line.len(), 3 | 6 | 8) && line.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid hex color on line {}",
            number + 1
        );
        let expand =
            |s: &str| u8::from_str_radix(s, 16).map(|v| if s.len() == 1 { v * 17 } else { v });
        let mut rgba = [255u8; 4];
        if line.len() == 3 {
            for (i, chunk) in line.as_bytes().chunks(1).enumerate() {
                let text = std::str::from_utf8(chunk)?;
                rgba[i] =
                    expand(text).with_context(|| format!("Invalid hex on line {}", number + 1))?;
            }
        } else {
            for (i, chunk) in line.as_bytes().chunks(2).enumerate() {
                let text = std::str::from_utf8(chunk)?;
                rgba[i] =
                    expand(text).with_context(|| format!("Invalid hex on line {}", number + 1))?;
            }
        }
        push_unique(&mut colors, rgba)?;
    }
    ensure!(!colors.is_empty(), "The palette file has no colors");
    Ok(colors)
}

fn parse_pal(text: &str) -> Result<Vec<Rgba>> {
    let mut lines = text.lines();
    let header = lines.next().context("Missing JASC header")?.trim();
    ensure!(header == "JASC-PAL", "Not a JASC palette");
    let version = lines.next().context("Missing version")?.trim();
    ensure!(version == "0100", "Unsupported JASC version {version}");
    let count: usize = lines
        .next()
        .context("Missing color count")?
        .trim()
        .parse()
        .context("Invalid color count")?;
    ensure!(
        count <= MAX_PALETTE_COLORS,
        "Palette exceeds {MAX_PALETTE_COLORS} colors"
    );
    let mut colors = Vec::new();
    for (number, line) in lines.enumerate() {
        if colors.len() == count {
            break;
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let channel = |value: Option<&str>| -> Result<u8> {
            let parsed: u32 = value
                .with_context(|| format!("Missing channel on color {}", number + 1))?
                .parse()
                .with_context(|| format!("Invalid channel on color {}", number + 1))?;
            ensure!(parsed <= 255, "Channel above 255 on color {}", number + 1);
            Ok(parsed as u8)
        };
        let red = channel(parts.next())?;
        let green = channel(parts.next())?;
        let blue = channel(parts.next())?;
        push_unique(&mut colors, [red, green, blue, 255])?;
    }
    ensure!(
        colors.len() == count,
        "Palette declares {count} colors but lists {}",
        colors.len()
    );
    Ok(colors)
}

fn write_gpl(colors: &[Rgba]) -> String {
    let mut out = String::from("GIMP Palette\nName: PixelForge\nColumns: 8\n#\n");
    for [r, g, b, _] in colors {
        out.push_str(&format!("{r:3} {g:3} {b:3}\t#{r:02X}{g:02X}{b:02X}\n"));
    }
    out
}

fn write_hex(colors: &[Rgba]) -> String {
    let mut out = String::new();
    for [r, g, b, a] in colors {
        if *a == 255 {
            out.push_str(&format!("{r:02x}{g:02x}{b:02x}\n"));
        } else {
            out.push_str(&format!("{r:02x}{g:02x}{b:02x}{a:02x}\n"));
        }
    }
    out
}

fn write_pal(colors: &[Rgba]) -> String {
    let mut out = format!("JASC-PAL\n0100\n{}\n", colors.len());
    for [r, g, b, _] in colors {
        out.push_str(&format!("{r} {g} {b}\n"));
    }
    out
}

#[cfg(test)]
mod tests;
