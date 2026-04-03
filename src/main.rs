use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use regex::Regex;

const FONT_EXTS: &[&str] = &["ttf", "otf", "vfont", "woff", "woff2"];
const STYLE_EXTS: &[&str] = &["css", "vcss_c", "xml", "vxml_c", "txt", "cfg"];

fn find_cs2_path() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let candidates = [
        home.join("z/SteamLibrary/steamapps/common/Counter-Strike Global Offensive"),
        home.join(".steam/steam/steamapps/common/Counter-Strike Global Offensive"),
        home.join(".local/share/Steam/steamapps/common/Counter-Strike Global Offensive"),
        PathBuf::from("/usr/share/steam/steamapps/common/Counter-Strike Global Offensive"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

fn find_files_by_ext(dir: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| extensions.contains(&x))
                .unwrap_or(false)
        })
        .map(|e| e.path().to_path_buf())
        .collect()
}

fn backup_fonts(font_dir: &Path, backup_dir: &Path) -> io::Result<usize> {
    fs::create_dir_all(backup_dir)?;
    println!("Creating backup directory: {}", backup_dir.display());
    let mut count = 0;
    for file in find_files_by_ext(font_dir, FONT_EXTS) {
        let rel = match file.strip_prefix(font_dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let dest = backup_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        if !dest.exists() {
            fs::copy(&file, &dest)?;
            println!("Backed up: {}", rel.display());
            count += 1;
        }
    }
    Ok(count)
}

fn replace_fonts(font_dir: &Path, replacement: &Path) -> io::Result<bool> {
    if !replacement.exists() {
        eprintln!("Error: Font file '{}' not found!", replacement.display());
        return Ok(false);
    }
    let files = find_files_by_ext(font_dir, FONT_EXTS);
    if files.is_empty() {
        eprintln!("\nNo font files found in {}", font_dir.display());
        eprintln!("\nLet me check what's actually in this directory:");
        list_fonts(font_dir);
        return Ok(false);
    }
    let data = fs::read(replacement)?;
    for file in &files {
        fs::write(file, &data)?;
        let rel = file.strip_prefix(font_dir).unwrap_or(file);
        println!("Replaced: {}", rel.display());
    }
    Ok(true)
}

fn list_fonts(font_dir: &Path) {
    println!("\nScanning: {}", font_dir.display());
    let files: Vec<_> = WalkDir::new(font_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .collect();
    if files.is_empty() {
        println!("Directory is empty!");
        return;
    }
    println!("\nFound {} files:", files.len());
    for entry in &files {
        let rel = entry.path().strip_prefix(font_dir).unwrap_or(entry.path());
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        println!("  - {} ({} bytes)", rel.display(), size);
    }
}

fn find_style_files(panorama_dir: &Path) -> Vec<PathBuf> {
    println!("\nSearching for style files in: {}", panorama_dir.display());
    let mut result = Vec::new();
    for ext in STYLE_EXTS {
        let files: Vec<_> = find_files_by_ext(panorama_dir, &[ext]);
        if !files.is_empty() {
            println!("  Found {} **/*.{} files", files.len(), ext);
            result.extend(files);
        }
    }
    result
}

fn find_vpk_files(cs2_path: &Path) -> Vec<PathBuf> {
    let game_dir = cs2_path.join("game/csgo");
    if !game_dir.exists() {
        return Vec::new();
    }
    let mut vpks: Vec<PathBuf> = find_files_by_ext(&game_dir, &["vpk"]);
    // Put pak01_dir.vpk first if present
    vpks.sort_by_key(|p| p.file_name().map(|n| n != "pak01_dir.vpk").unwrap_or(true));
    vpks
}

fn backup_style_files(style_files: &[PathBuf], backup_dir: &Path) -> io::Result<usize> {
    let backup_style_dir = backup_dir.join("style_backup");
    fs::create_dir_all(&backup_style_dir)?;
    let mut count = 0;
    for file in style_files {
        let backup_name = file.to_string_lossy().replace(['/', '\\', ':'], "_");
        let dest = backup_style_dir.join(&backup_name);
        if !dest.exists() {
            fs::copy(file, &dest)?;
            count += 1;
        }
    }
    Ok(count)
}

fn adjust_fontconfig_pixelsize(source: &Path, dest: &Path, scale_factor: f64, font_family: Option<&str>) -> bool {
    let content = match fs::read_to_string(source) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("  Error reading {}: {}", source.display(), e);
            return false;
        }
    };

    let new_content = if content.contains(r#"<edit name="pixelsize""#) {
        let re = Regex::new(r"(<double>)([\d.]+)(</double>)").unwrap();
        re.replace_all(&content, |caps: &regex::Captures| {
            let original: f64 = caps[2].parse().unwrap_or(1.0);
            format!("{}{}{}", &caps[1], original * scale_factor, &caps[3])
        })
        .into_owned()
    } else {
        let mut rule = String::from("\n\t<!-- Added by CS2 Font Replacer -->\n\t<match target=\"font\">");
        if let Some(family) = font_family {
            rule.push_str(&format!(
                "\n\t\t<test name=\"family\">\n\t\t\t<string>{}</string>\n\t\t</test>",
                family
            ));
        }
        rule.push_str(&format!(
            "\n\t\t<edit name=\"pixelsize\" mode=\"assign\">\n\t\t\t<times>\n\t\t\t\t<name>pixelsize</name>\n\t\t\t\t<double>{}</double>\n\t\t\t</times>\n\t\t</edit>\n\t</match>\n",
            scale_factor
        ));
        content.replace("</fontconfig>", &(rule + "</fontconfig>"))
    };

    match fs::write(dest, new_content) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("  Error writing {}: {}", dest.display(), e);
            false
        }
    }
}

fn adjust_fontconfig_files(font_dir: &Path, backup_dir: &Path, scale_factor: f64, font_family: Option<&str>) -> usize {
    let conf_dir = font_dir.join("conf.d");
    if !conf_dir.exists() {
        println!("No conf.d directory found at {}", conf_dir.display());
        return 0;
    }

    let valve_conf = conf_dir.join("95-valve.conf");
    let custom_conf = conf_dir.join("96-custom-scale.conf");
    let conf_backup_dir = backup_dir.join("conf_backup");
    let mut modified = 0;

    if valve_conf.exists() {
        println!("\nModifying {}...", valve_conf.file_name().unwrap().to_string_lossy());

        // Ensure we always scale from the original file, not from a previously-modified copy.
        let valve_conf_backup = conf_backup_dir.join("95-valve.conf");
        if !valve_conf_backup.exists() {
            if let Err(e) = fs::create_dir_all(&conf_backup_dir) {
                eprintln!("  Warning: could not create conf backup directory: {}", e);
            } else if let Err(e) = fs::copy(&valve_conf, &valve_conf_backup) {
                eprintln!("  Warning: could not backup 95-valve.conf: {}", e);
            }
        }
        let source = if valve_conf_backup.exists() { &valve_conf_backup } else { &valve_conf };

        if adjust_fontconfig_pixelsize(source, &valve_conf, scale_factor, font_family) {
            modified += 1;
        }
    } else {
        println!("\nCreating {}...", custom_conf.file_name().unwrap().to_string_lossy());
        let content = format!(
            "<?xml version='1.0'?>\n<!DOCTYPE fontconfig SYSTEM 'fonts.dtd'>\n<fontconfig>\n\t<!-- Custom font scaling -->\n\t<match target=\"font\">\n\t\t<edit name=\"pixelsize\" mode=\"assign\">\n\t\t\t<times>\n\t\t\t\t<name>pixelsize</name>\n\t\t\t\t<double>{}</double>\n\t\t\t</times>\n\t\t</edit>\n\t</match>\n</fontconfig>\n",
            scale_factor
        );
        if fs::write(&custom_conf, content).is_ok() {
            modified += 1;
        }
    }
    modified
}

fn restore_fonts(font_dir: &Path, backup_dir: &Path) -> io::Result<bool> {
    if !backup_dir.exists() {
        println!("No backup found!");
        return Ok(false);
    }
    let mut restored = false;
    for entry in WalkDir::new(backup_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
    {
        let rel = match entry.path().strip_prefix(backup_dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        // Skip files in the style_backup and conf_backup sub-directories
        if rel.starts_with("style_backup") || rel.starts_with("conf_backup") {
            continue;
        }
        let target = font_dir.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(entry.path(), &target)?;
        println!("Restored: {}", rel.display());
        restored = true;
    }

    // Restore conf backup (95-valve.conf) if present
    let conf_backup = backup_dir.join("conf_backup").join("95-valve.conf");
    if conf_backup.exists() {
        let live_conf = font_dir.join("conf.d").join("95-valve.conf");
        if let Some(parent) = live_conf.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&conf_backup, &live_conf)?;
        println!("Restored: conf.d/95-valve.conf");
        restored = true;
    }

    Ok(restored)
}

fn restore_style_files(backup_dir: &Path) -> io::Result<bool> {
    let backup_style_dir = backup_dir.join("style_backup");
    if !backup_style_dir.exists() {
        println!("No style file backup found!");
        return Ok(false);
    }
    let mut restored = false;
    for entry in WalkDir::new(&backup_style_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
    {
        // The backup name was built by replacing '/', '\', ':' with '_'.
        // We attempt to reconstruct the original path on a best-effort basis
        // (paths with underscores in their original components cannot be perfectly recovered).
        let name = entry.path().file_name().unwrap().to_string_lossy();
        // Remove the leading '_' (which replaced the leading '/') and turn remaining '_' into '/'
        let original_path = PathBuf::from("/".to_owned() + &name.replacen('_', "", 1).replace('_', "/"));
        if original_path.exists() {
            fs::copy(entry.path(), &original_path)?;
            println!("Restored: {}", original_path.display());
            restored = true;
        } else {
            eprintln!(
                "Warning: Could not restore '{}' — target path '{}' does not exist",
                name,
                original_path.display()
            );
        }
    }
    Ok(restored)
}

fn read_line(prompt: &str) -> String {
    print!("{}", prompt);
    io::stdout().flush().unwrap();
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    input.trim().to_owned()
}

fn main() -> io::Result<()> {
    println!("=== CS2 Font Replacer for Linux ===\n");

    let cs2_path = match find_cs2_path() {
        Some(p) => {
            println!("Found CS2 at: {}\n", p.display());
            p
        }
        None => {
            println!("CS2 installation not found!");
            let input = read_line("Enter CS2 installation path manually (or press Enter to exit): ");
            if input.is_empty() {
                return Ok(());
            }
            let p = PathBuf::from(shellexpand_tilde(&input));
            if !p.exists() {
                eprintln!("Invalid path!");
                return Ok(());
            }
            p
        }
    };

    let font_dir = cs2_path.join("game/csgo/panorama/fonts");
    let panorama_dir = cs2_path.join("game/csgo/panorama");
    let backup_dir = cs2_path.join("font_backup");

    if !font_dir.exists() {
        eprintln!("Font directory not found at: {}", font_dir.display());
        eprintln!("The font location may have changed. Please check manually.");
        return Ok(());
    }

    println!("Options:");
    println!("1. Replace fonts");
    println!("2. Adjust font sizes (pixelsize)");
    println!("3. Replace fonts and adjust sizes");
    println!("4. Scan for style files (diagnostic)");
    println!("5. Restore original fonts and sizes");
    println!("6. Exit");

    let choice = read_line("\nEnter choice (1-6): ");

    match choice.as_str() {
        "1" => {
            println!("\nNote: This will backup your original fonts first.");
            let font_path = read_line("Enter path to replacement font file (.ttf or .otf): ");
            if font_path.is_empty() {
                println!("No font specified!");
                return Ok(());
            }
            let font_path = PathBuf::from(shellexpand_tilde(&font_path));

            println!("\n--- Backing up original fonts ---");
            backup_fonts(&font_dir, &backup_dir)?;

            println!("\n--- Replacing fonts ---");
            if replace_fonts(&font_dir, &font_path)? {
                println!("\n✓ Fonts replaced successfully!");
                println!("Restart CS2 to see changes.");
            } else {
                println!("\n✗ Font replacement failed!");
            }
        }
        "2" => {
            let scale_input = read_line(
                "Enter font size scale factor (e.g., 1.2 for 20% larger, 0.8 for 20% smaller): ",
            );
            let scale_factor: f64 = match scale_input.parse() {
                Ok(v) if v > 0.0 => v,
                Ok(_) => {
                    println!("Scale factor must be positive!");
                    return Ok(());
                }
                Err(_) => {
                    println!("Invalid scale factor!");
                    return Ok(());
                }
            };

            println!("\n--- Finding style files ---");
            let style_files = find_style_files(&panorama_dir);
            if style_files.is_empty() {
                println!("No style files found (they may be packed inside VPK archives).");
                println!("Proceeding with fontconfig adjustment...");
            } else {
                println!("Found {} style files", style_files.len());
                println!("\n--- Backing up style files ---");
                backup_style_files(&style_files, &backup_dir)?;
            }

            println!("\n--- Adjusting font sizes ---");
            let modified = adjust_fontconfig_files(&font_dir, &backup_dir, scale_factor, None);
            if modified > 0 {
                println!("\n✓ Modified {} files!", modified);
                println!("Restart CS2 to see changes.");
            } else {
                println!("\n✗ No pixelsize values found to modify!");
            }
        }
        "3" => {
            println!("\nNote: This will backup your original fonts and style files.");
            let font_path = read_line("Enter path to replacement font file (.ttf or .otf): ");
            if font_path.is_empty() {
                println!("No font specified!");
                return Ok(());
            }
            let font_path = PathBuf::from(shellexpand_tilde(&font_path));

            let scale_input = read_line(
                "Enter font size scale factor (e.g., 1.2 for 20% larger, 0.8 for 20% smaller): ",
            );
            let scale_factor: f64 = match scale_input.parse() {
                Ok(v) if v > 0.0 => v,
                Ok(_) => {
                    println!("Scale factor must be positive!");
                    return Ok(());
                }
                Err(_) => {
                    println!("Invalid scale factor!");
                    return Ok(());
                }
            };

            println!("\n--- Backing up original fonts ---");
            backup_fonts(&font_dir, &backup_dir)?;

            println!("\n--- Finding style files ---");
            let style_files = find_style_files(&panorama_dir);
            if !style_files.is_empty() {
                println!("Found {} style files", style_files.len());
                println!("\n--- Backing up style files ---");
                backup_style_files(&style_files, &backup_dir)?;
            }

            println!("\n--- Replacing fonts ---");
            let fonts_success = replace_fonts(&font_dir, &font_path)?;

            println!("\n--- Adjusting font sizes ---");
            let modified = adjust_fontconfig_files(&font_dir, &backup_dir, scale_factor, None);
            println!("Modified {} files", modified);

            if fonts_success {
                println!("\n✓ Fonts replaced and sizes adjusted!");
                println!("Restart CS2 to see changes.");
            } else {
                println!("\n✗ Font replacement failed!");
            }
        }
        "4" => {
            println!("\n--- Scanning for style files ---");
            let style_files = find_style_files(&panorama_dir);
            if !style_files.is_empty() {
                println!("\nTotal style files found: {}", style_files.len());
                println!("\nFirst 20 files:");
                for f in style_files.iter().take(20) {
                    let rel = f.strip_prefix(&cs2_path).unwrap_or(f);
                    println!("  - {}", rel.display());
                }
                if style_files.len() > 20 {
                    println!("  ... and {} more", style_files.len() - 20);
                }
            }

            println!("\n--- Checking for VPK archives ---");
            let vpks = find_vpk_files(&cs2_path);
            if vpks.is_empty() {
                println!("No VPK files found.");
            } else {
                println!("Found {} VPK files:", vpks.len());
                for vpk in vpks.iter().take(10) {
                    println!("  - {}", vpk.file_name().unwrap().to_string_lossy());
                }
                println!("\nNote: Style files may be packed inside VPK archives.");
                println!("You may need GCFScape or vpk.exe to extract and modify them.");
            }
        }
        "5" => {
            println!("\n--- Restoring original fonts ---");
            let fonts_restored = restore_fonts(&font_dir, &backup_dir)?;

            println!("\n--- Restoring style files ---");
            let style_restored = restore_style_files(&backup_dir)?;

            if fonts_restored || style_restored {
                println!("\n✓ Restoration complete!");
                println!("Restart CS2 to see changes.");
            } else {
                println!("\n✗ Restoration failed!");
            }
        }
        "6" => println!("Exiting..."),
        _ => println!("Invalid choice!"),
    }

    Ok(())
}

/// Expand a leading `~` to the user's home directory.
fn shellexpand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix('~') {
        if let Some(home) = dirs::home_dir() {
            return home.to_string_lossy().into_owned() + rest;
        }
    }
    path.to_owned()
}
