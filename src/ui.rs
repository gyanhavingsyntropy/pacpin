// pacpin - Declarative Package Resolver & Upgrade Engine for Arch Linux / CachyOS
// Copyright (C) 2026 Gyan <330976822+gyanhavingsyntropy@users.noreply.github.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.

use crate::preview::{RequestedItem, RequestedStatus, TransactionPreview, partition_new_dependencies};
use crate::resolver::{ResolveResult, ResolvedPackage};
use colored::Colorize;
use std::collections::HashSet;
use std::io::{self, IsTerminal, Write};
use terminal_size::{terminal_size, Width};

pub fn get_terminal_width() -> usize {
    // COLUMNS can be inherited from the shell and remain stale after resize.
    // Measure the live output terminal; use COLUMNS for redirected output.
    let measured = if io::stdout().is_terminal() {
        terminal_size().map(|(Width(width), _)| width as usize)
    } else { None };
    choose_terminal_width(measured, std::env::var("COLUMNS").ok().as_deref())
}

fn choose_terminal_width(measured: Option<usize>, columns: Option<&str>) -> usize {
    measured.filter(|width| *width > 0)
        .or_else(|| columns.and_then(|value| value.parse().ok()).filter(|width| *width > 0))
        .unwrap_or(80)
}

pub fn truncate_str(s: &str, max_w: usize) -> String {
    if str_width(s) <= max_w {
        return s.to_string();
    }
    if max_w == 0 {
        return String::new();
    }
    if max_w == 1 {
        return "…".to_string();
    }
    let target_w = max_w.saturating_sub(1);
    let mut res = String::new();
    let mut current_w = 0;
    for ch in s.chars() {
        let cw = char_width(ch);
        if current_w + cw > target_w {
            break;
        }
        res.push(ch);
        current_w += cw;
    }
    res.push('…');
    res
}

pub fn format_repo_name(repo: &str, max_w: usize) -> String {
    let full = format!("[{}]", repo);
    if str_width(&full) <= max_w {
        return full;
    }
    if let Some(stripped) = repo.strip_prefix("cachyos-") {
        let abbr = format!("[c-{}]", stripped);
        if str_width(&abbr) <= max_w {
            return abbr;
        }
    }
    truncate_str(&full, max_w)
}

pub fn format_version_diff(old_ver: &str, new_ver: &str, max_w: usize) -> String {
    let full = format!("{} ➔ {}", old_ver, new_ver);
    if str_width(&full) <= max_w {
        return full;
    }
    let old_clean = old_ver.split(':').next_back().unwrap_or(old_ver);
    let new_clean = new_ver.split(':').next_back().unwrap_or(new_ver);
    let clean = format!("{} ➔ {}", old_clean, new_clean);
    if str_width(&clean) <= max_w {
        return clean;
    }
    let target_only = format!("➔ {}", new_clean);
    if str_width(&target_only) <= max_w {
        return target_only;
    }
    truncate_str(&clean, max_w)
}

pub fn print_banner() {
    let version = format!("pacpin v{}", env!("CARGO_PKG_VERSION"));
    let channel = if env!("CARGO_PKG_VERSION").contains('-') {
        " [EXPERIMENTAL]".yellow().bold().to_string()
    } else {
        String::new()
    };
    println!(
        "\n{}{} • {} {}",
        version.bold().cyan(),
        channel,
        "Declarative Package Resolver & Upgrade Engine".dimmed(),
        "(GPLv3)".dimmed()
    );
    crate::alias::AliasManager::check_and_notify_once();
}

pub fn char_width(ch: char) -> usize {
    let cp = ch as u32;
    if cp < 0x20 || (0x7F..=0x9F).contains(&cp) {
        return 0; // Control characters
    }
    // Zero-width characters (ZWJ, soft hyphen, etc.)
    if cp == 0xAD
        || (0x200B..=0x200F).contains(&cp)
        || cp == 0xFEFF
        || (0x2060..=0x206F).contains(&cp)
    {
        return 0;
    }
    // Wide characters and emojis:
    // CJK, Hangul, Fullwidth forms, Miscellaneous Symbols and Pictographs, Emoticons, etc.
    if (0x1100..=0x115F).contains(&cp)
        || (0x231A..=0x231B).contains(&cp)
        || (0x23E9..=0x23FA).contains(&cp)
        || (0x25FD..=0x25FE).contains(&cp)
        || (0x2614..=0x2615).contains(&cp)
        || (0x2648..=0x2653).contains(&cp)
        || (0x267F..=0x27BF).contains(&cp)
        || (0x2B1B..=0x2B55).contains(&cp)
        || (0x2E80..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE19).contains(&cp)
        || (0xFE30..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F000..=0x1FFFF).contains(&cp)
        || (0x20000..=0x3FFFF).contains(&cp)
    {
        return 2;
    }
    1
}

pub fn str_width(s: &str) -> usize {
    let clean = crate::utils::sanitize_display_text(s);
    clean.chars().map(char_width).sum()
}

pub fn format_size(bytes_val: i64) -> String {
    let abs_val = bytes_val.abs() as f64;
    if abs_val < 1024.0 {
        format!("{} B", bytes_val)
    } else if abs_val < 1024.0 * 1024.0 {
        format!("{:.1} KiB", (bytes_val as f64) / 1024.0)
    } else if abs_val < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} MiB", (bytes_val as f64) / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GiB", (bytes_val as f64) / (1024.0 * 1024.0 * 1024.0))
    }
}

pub fn format_delta_text(delta: i64) -> (String, colored::Color) {
    if delta > 0 {
        (format!("+{}", format_size(delta)), colored::Color::Yellow)
    } else if delta < 0 {
        (
            format!("-{}", format_size(delta.abs())),
            colored::Color::Green,
        )
    } else {
        ("~0 B".to_string(), colored::Color::BrightBlack)
    }
}

pub fn prompt_items_selection(prompt_text: &str, items: &[String]) -> Vec<String> {
    if items.is_empty() {
        return Vec::new();
    }

    print!("\n{} ", prompt_text.bold());
    let _ = io::stdout().flush();

    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        println!();
        return Vec::new();
    }
    let raw = input.trim();
    parse_selection_indices(raw, items)
}

pub fn parse_selection_indices(raw: &str, items: &[String]) -> Vec<String> {
    if raw.is_empty() || raw.eq_ignore_ascii_case("all") {
        return items.to_vec();
    }
    if raw.eq_ignore_ascii_case("none") || raw == "^" {
        return Vec::new();
    }

    let (invert, tokens_str) = if let Some(stripped) = raw.strip_prefix('^') {
        (true, stripped)
    } else {
        (false, raw)
    };

    let total = items.len();
    let mut selected_indices = HashSet::new();

    for token in tokens_str.replace(',', " ").split_whitespace() {
        if token.contains('-') {
            let parts: Vec<&str> = token.splitn(2, '-').collect();
            if let (Ok(s), Ok(e)) = (parts[0].parse::<usize>(), parts[1].parse::<usize>()) {
                let start = s.min(e);
                let end = s.max(e);
                for idx in start..=end {
                    if idx >= 1 && idx <= total {
                        selected_indices.insert(idx);
                    }
                }
            }
        } else if let Ok(idx) = token.parse::<usize>() {
            if idx >= 1 && idx <= total {
                selected_indices.insert(idx);
            }
        }
    }

    let mut chosen_indices: Vec<usize> = if invert {
        (1..=total)
            .filter(|i| !selected_indices.contains(i))
            .collect()
    } else {
        selected_indices.into_iter().collect()
    };
    chosen_indices.sort();

    chosen_indices
        .into_iter()
        .map(|i| items[i - 1].clone())
        .collect()
}

pub fn prompt_multiselect(title: &str, repo: &str, items: &[String]) -> Vec<String> {
    if items.is_empty() {
        return Vec::new();
    }

    if io::stdin().is_terminal() {
        let subtitle = format!(
            "Select companion packages from [{}] to avoid version mismatches",
            repo
        );
        let checkbox_items: Vec<crate::tui_select::CheckboxItem> = items
            .iter()
            .map(|name| {
                crate::tui_select::CheckboxItem::new(
                    name.clone(),
                    name.clone(),
                    format!("from [{}]", repo),
                    true,
                    true,
                )
            })
            .collect();

        if let Some(selected) =
            crate::tui_select::run_checkbox_menu(title, &subtitle, &checkbox_items)
        {
            return selected;
        } else {
            return Vec::new();
        }
    }

    println!("\n{} {}:", "::".cyan(), title.bold());
    println!("{} Repository {}", "::".cyan(), repo.green());

    let formatted_items: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(i, name)| format!("{}) {}", i + 1, name))
        .collect();

    let mut current_line = String::from("   ");
    for item_str in &formatted_items {
        if current_line.len() + item_str.len() + 2 > 80 {
            println!("{}", current_line.trim_end());
            current_line = format!("   {}  ", item_str);
        } else {
            current_line.push_str(item_str);
            current_line.push_str("  ");
        }
    }
    if !current_line.trim().is_empty() {
        println!("{}", current_line.trim_end());
    }

    prompt_items_selection("Enter a selection (default=all, 'none' to skip):", items)
}

pub fn render_orphans_summary(orphans: &[crate::db::OrphanPackage]) {
    if orphans.is_empty() {
        return;
    }

    let pure: Vec<(usize, &crate::db::OrphanPackage)> = orphans
        .iter()
        .enumerate()
        .filter(|(_, o)| o.is_pure())
        .collect();

    let optional: Vec<(usize, &crate::db::OrphanPackage)> = orphans
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.is_pure())
        .collect();

    let tot_size: i64 = orphans.iter().map(|o| o.isize).sum();
    let tot_size_str = format_size(tot_size);

    println!(
        "\n{}",
        format!(
            "🧹 Orphaned Packages Detected ({} unneeded — {}):",
            orphans.len(),
            tot_size_str
        )
        .bold()
        .yellow()
    );

    let render_row = |idx: usize, o: &crate::db::OrphanPackage| {
        let size_str = format_size(o.isize);
        let note = if o.is_projected {
            format!(
                " [{}]",
                format!("projected: dropped by {}", o.dropped_by.join(", ")).cyan()
            )
        } else if !o.optional_for.is_empty() {
            format!(" (opt for: {})", o.optional_for.join(", ").dimmed())
        } else if !o.required_by_optional.is_empty() {
            format!(" (req by: {})", o.required_by_optional.join(", ").dimmed())
        } else {
            String::new()
        };

        let desc_str = if !o.desc.is_empty() {
            format!(" — {}", o.desc.dimmed())
        } else {
            String::new()
        };

        println!(
            "  {:>2}) {:<26} {:<16} {:>10}{}{}",
            idx + 1,
            o.name.bold(),
            o.version.dimmed(),
            size_str.yellow(),
            note,
            desc_str
        );
    };

    if !pure.is_empty() {
        let pure_size: i64 = pure.iter().map(|(_, o)| o.isize).sum();
        println!(
            "  {}",
            format!(
                "▶ Pure Orphans ({} unneeded — {}) [pre-selected]:",
                pure.len(),
                format_size(pure_size)
            )
            .green()
            .bold()
        );
        for (i, o) in &pure {
            render_row(*i, o);
        }
    }

    if !optional.is_empty() {
        let opt_size: i64 = optional.iter().map(|(_, o)| o.isize).sum();
        if !pure.is_empty() {
            println!();
        }
        println!(
            "  {}",
            format!(
                "▶ Optional Dependencies ({} unneeded strictly — {}) [Used optionally by installed apps]:",
                optional.len(),
                format_size(opt_size)
            )
            .yellow()
            .bold()
        );
        for (i, o) in &optional {
            render_row(*i, o);
        }
    }
}

pub fn prompt_orphan_selection(
    orphans: &[crate::db::OrphanPackage],
    is_after_upgrade: bool,
) -> Vec<String> {
    if orphans.is_empty() {
        return Vec::new();
    }
    crate::progress::selection_operation(|| orphan_selection_inner(orphans, is_after_upgrade))
}

fn orphan_selection_inner(
    orphans: &[crate::db::OrphanPackage],
    is_after_upgrade: bool,
) -> Vec<String> {

    if io::stdin().is_terminal() {
        let title = if is_after_upgrade {
            "CLEAN ORPHANED PACKAGES AFTER UPGRADE"
        } else {
            "SELECT ORPHANED PACKAGES TO REMOVE"
        };
        let subtitle = "Pure orphans are pre-selected ([x]). Optional plugins are unchecked ([ ]).";

        let checkbox_items: Vec<crate::tui_select::CheckboxItem> = orphans
            .iter()
            .map(|o| {
                let is_pure = o.is_pure();
                let size_str = format_size(o.isize);
                let note = if o.is_projected && !o.dropped_by.is_empty() {
                    format!("(dropped by: {})", o.dropped_by.join(", "))
                } else if !o.optional_for.is_empty() {
                    format!("(for: {})", o.optional_for.join(", "))
                } else if !o.required_by_optional.is_empty() {
                    format!("(req by: {})", o.required_by_optional.join(", "))
                } else {
                    String::new()
                };

                let desc = match (!note.is_empty(), !o.desc.is_empty()) {
                    (true, true) => format!("{} {} — {}", size_str, note, o.desc),
                    (true, false) => format!("{} {}", size_str, note),
                    (false, true) => format!("{} — {}", size_str, o.desc),
                    (false, false) => size_str,
                };
                crate::tui_select::CheckboxItem::new(
                    o.name.clone(),
                    o.name.clone(),
                    desc,
                    is_pure,
                    is_pure,
                )
            })
            .collect();

        if let Some(selected) =
            crate::tui_select::run_checkbox_menu(title, subtitle, &checkbox_items)
        {
            let notice = if selected.is_empty() {
                ":: Orphan cleanup skipped (no packages selected).".into()
            } else {
                format!(":: Orphan review confirmed: {} package{} selected for removal{}.",
                    selected.len(), if selected.len() == 1 { "" } else { "s" },
                    if is_after_upgrade { " after a successful upgrade" } else { "" })
            };
            for line in wrap_field(&notice, "", "  ", get_terminal_width()) {
                println!("{line}");
            }
            return selected;
        } else {
            println!(":: Orphan cleanup skipped.");
            return Vec::new();
        }
    }

    let pure_names: Vec<String> = orphans
        .iter()
        .filter(|o| o.optional_for.is_empty())
        .map(|o| o.name.clone())
        .collect();

    let all_names: Vec<String> = orphans.iter().map(|o| o.name.clone()).collect();

    let prompt_msg = if is_after_upgrade {
        if !pure_names.is_empty() {
            "Remove orphaned packages after upgrade? (default=pure, 'p' for pure, 'all' for all, 'none' to skip):"
        } else {
            "Remove orphaned packages after upgrade? (default=all, 'none' to skip):"
        }
    } else {
        if !pure_names.is_empty() {
            "Enter orphaned packages to remove (default=pure, 'p' for pure, 'all' for all, 'none' to skip):"
        } else {
            "Enter orphaned packages to remove (default=all, 'none' to skip):"
        }
    };

    print!("\n{} ", prompt_msg.bold());
    let _ = io::stdout().flush();

    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        println!();
        return Vec::new();
    }
    let raw = input.trim();

    if raw.is_empty() {
        if !pure_names.is_empty() {
            return pure_names;
        } else {
            return all_names;
        }
    }

    if raw.eq_ignore_ascii_case("p")
        || raw.eq_ignore_ascii_case("pure")
        || raw.eq_ignore_ascii_case("safe")
    {
        return pure_names;
    }

    if raw.eq_ignore_ascii_case("a") || raw.eq_ignore_ascii_case("all") {
        return all_names;
    }

    if raw.eq_ignore_ascii_case("n") || raw.eq_ignore_ascii_case("none") || raw == "^" {
        return Vec::new();
    }

    parse_selection_indices(raw, &all_names)
}

pub fn render_transaction_view(
    data: &ResolveResult,
    helper: &str,
    external_updates: &[crate::integrations::ExternalUpdate],
) -> Vec<ResolvedPackage> {
    render_transaction_plan(data, helper, external_updates, None)
}

pub struct PlanDetails<'a> {
    pub preview: &'a TransactionPreview,
    pub explicit_names: &'a HashSet<String>,
    pub requested: &'a [RequestedItem],
    pub cache: Option<CacheSummary>,
}

/// Cache files belonging to eligible planned managers, before new downloads.
/// Unknown sizes are retained separately; they must never become zero bytes.
#[derive(Default)]
pub struct CacheSummary {
    pub bytes: u64,
    pub unknown_managers: Vec<String>,
}

pub fn render_transaction_plan(
    data: &ResolveResult,
    helper: &str,
    external_updates: &[crate::integrations::ExternalUpdate],
    details: Option<PlanDetails<'_>>,
) -> Vec<ResolvedPackage> {
    let updates = &data.updates;
    let held = &data.held_packages;

    if !data.unresolved_pins.is_empty() {
        println!(
            "\n{}",
            format!("⚠ Unresolved Custom Pins ({}):", data.unresolved_pins.len())
                .yellow()
                .bold()
        );
        for (pkg, repo) in &data.unresolved_pins {
            println!("  • {:<28} ➔ [{}] NOT FOUND", pkg.bold(), repo.red());
        }
    }

    if !held.is_empty() {
        println!(
            "\n{}",
            format!("⏸ Held Packages ({}):", held.len()).yellow().bold()
        );
        for p in held {
            let cand_ver = p
                .candidate
                .as_ref()
                .map(|c| c.version.as_str())
                .unwrap_or("unknown");
            let reason = if p.hold_reason.is_empty() {
                "held"
            } else {
                p.hold_reason.as_str()
            };
            let state_badge = match p.state.as_str() {
                "custom" => "[custom]".cyan(),
                "sticky" => "[sticky]".blue(),
                _ => "[default]".dimmed(),
            };
            let target_repo = p
                .candidate
                .as_ref()
                .map(|c| format!("[{}]", c.repo))
                .unwrap_or_default();
            println!(
                "  • {} {:<24} {:<10} : {} ➔ {}  ({})",
                state_badge,
                p.name.bold(),
                target_repo.dimmed(),
                p.installed_ver,
                cand_ver,
                reason.yellow()
            );
        }
    }

    if updates.is_empty() && external_updates.is_empty() && details.as_ref().is_none_or(|d| d.preview.adds.is_empty() && d.requested.iter().all(|p| p.status == RequestedStatus::AlreadyCurrent)) {
        if held.is_empty() {
            println!("\n{}", "✔ No updates found in the checked scope.".green());
            if !data.repos.is_empty() {
                println!(
                    "  {} packages inspected across {} repositories.",
                    data.installed_count,
                    data.repos.len()
                );
            }
        }
        return Vec::new();
    }

    let term_w = get_terminal_width();
    let avail = term_w.saturating_sub(2);
    let narrow = term_w < 80;

    let mut tot_csize: i64 = 0;
    let mut tot_isize: i64 = 0;
    let mut tot_delta: i64 = 0;
    let mut has_known_delta = false;
    let mut pacman_count = 0;
    let mut aur_count = 0;

    if !updates.is_empty() {
        println!(
            "\n{}",
            format!("Pending Package Transactions ({}):", updates.len()).bold()
        );

        let is_full = avail >= 115;
        let is_medium = (95..115).contains(&avail);

        let max_repo_len = updates
            .iter()
            .map(|p| {
                p.candidate
                    .as_ref()
                    .map(|c| format_repo_name(&c.repo, 18).len())
                    .unwrap_or(6)
            })
            .max()
            .unwrap_or(6)
            .clamp(6, if is_full { 18 } else { 14 });

        let repo_w = max_repo_len;

        let (pkg_w, ver_w) = if is_full {
            let fixed = 9 + repo_w + 10 + 10 + 11 + 6;
            let rem = avail.saturating_sub(fixed);
            let pw = (rem * 48 / 100).max(22);
            let vw = rem.saturating_sub(pw).max(20);
            (pw, vw)
        } else if is_medium {
            let fixed = 9 + repo_w + 10 + 10 + 5;
            let rem = avail.saturating_sub(fixed);
            let pw = (rem * 50 / 100).max(20);
            let vw = rem.saturating_sub(pw).max(18);
            (pw, vw)
        } else {
            let fixed = 9 + repo_w + 10 + 4;
            let rem = avail.saturating_sub(fixed);
            let pw = (rem * 52 / 100).max(18);
            let vw = rem.saturating_sub(pw).max(16);
            (pw, vw)
        };

        if !narrow && is_full {
            println!(
                "  {:<9} {:<pw$} {:<rw$} {:<vw$} {:>10} {:>10} {:>11}",
                "STATE",
                "PACKAGE",
                "REPO",
                "VERSION",
                "DOWNLOAD",
                "INSTALLED",
                "NET DELTA",
                pw = pkg_w,
                rw = repo_w,
                vw = ver_w
            );
            println!(
                "  {:<9} {:<pw$} {:<rw$} {:<vw$} {:>10} {:>10} {:>11}",
                "─────────",
                "─".repeat(pkg_w),
                "─".repeat(repo_w),
                "─".repeat(ver_w),
                "──────────",
                "──────────",
                "───────────",
                pw = pkg_w,
                rw = repo_w,
                vw = ver_w
            );
        } else if !narrow && is_medium {
            println!(
                "  {:<9} {:<pw$} {:<rw$} {:<vw$} {:>10} {:>10}",
                "STATE",
                "PACKAGE",
                "REPO",
                "VERSION",
                "DOWNLOAD",
                "NET DELTA",
                pw = pkg_w,
                rw = repo_w,
                vw = ver_w
            );
            println!(
                "  {:<9} {:<pw$} {:<rw$} {:<vw$} {:>10} {:>10}",
                "─────────",
                "─".repeat(pkg_w),
                "─".repeat(repo_w),
                "─".repeat(ver_w),
                "──────────",
                "──────────",
                pw = pkg_w,
                rw = repo_w,
                vw = ver_w
            );
        } else if !narrow {
            println!(
                "  {:<9} {:<pw$} {:<rw$} {:<vw$} {:>10}",
                "STATE",
                "PACKAGE",
                "REPO",
                "VERSION",
                "NET DELTA",
                pw = pkg_w,
                rw = repo_w,
                vw = ver_w
            );
            println!(
                "  {:<9} {:<pw$} {:<rw$} {:<vw$} {:>10}",
                "─────────",
                "─".repeat(pkg_w),
                "─".repeat(repo_w),
                "─".repeat(ver_w),
                "──────────",
                pw = pkg_w,
                rw = repo_w,
                vw = ver_w
            );
        }

        for p in updates {
            let cand = match p.candidate.as_ref() {
                Some(c) => c,
                None => continue,
            };

            if cand.is_aur {
                aur_count += 1;
            } else {
                pacman_count += 1;
            }

            let state_str = if p.state == "custom" {
                if p.is_downgrade {
                    format!("{:<9}", "[down]").red()
                } else if p.update_type == "pin_sync" {
                    format!("{:<9}", "[sync]").magenta()
                } else {
                    format!("{:<9}", "[custom]").cyan()
                }
            } else if p.state == "sticky" {
                format!("{:<9}", "[sticky]").blue()
            } else {
                format!("{:<9}", "[default]").green()
            };

            let repo_raw = format_repo_name(&cand.repo, repo_w);
            let padded_repo = format!("{:<rw$}", repo_raw, rw = repo_w);
            let repo_str = if p.state == "custom" {
                padded_repo.yellow()
            } else if p.state == "sticky" {
                padded_repo.blue()
            } else {
                padded_repo.dimmed()
            };

            let pkg_raw = truncate_str(&p.name, pkg_w);
            let pkg_str = format!("{:<pw$}", pkg_raw, pw = pkg_w).bold();
            let ver_raw = format_version_diff(&p.installed_ver, &cand.version, ver_w);
            let ver_str = format!("{:<vw$}", ver_raw, vw = ver_w);

            let csize_str = if !cand.is_aur && cand.csize > 0 {
                format_size(cand.csize)
            } else {
                "-".to_string()
            };
            let isize_str = if !cand.is_aur && cand.isize > 0 {
                format_size(cand.isize)
            } else {
                "-".to_string()
            };
            let display_delta = if cand.is_aur { None } else { p.net_delta };
            let (delta_raw, delta_color) = if let Some(delta) = display_delta {
                format_delta_text(delta)
            } else {
                ("-".to_string(), colored::Color::BrightBlack)
            };

            let csize_padded = format!("{:>10}", csize_str).dimmed();
            let isize_padded = format!("{:>10}", isize_str).dimmed();
            let delta_11 = if display_delta.is_some() {
                format!("{:>11}", delta_raw).color(delta_color)
            } else {
                format!("{:>11}", delta_raw).dimmed()
            };
            let delta_10 = if display_delta.is_some() {
                format!("{:>10}", delta_raw).color(delta_color)
            } else {
                format!("{:>10}", delta_raw).dimmed()
            };

            if !cand.is_aur {
                tot_csize = tot_csize.saturating_add(cand.csize.max(0));
                tot_isize = tot_isize.saturating_add(cand.isize.max(0));
            }
            if let Some(delta) = display_delta {
                tot_delta = tot_delta.saturating_add(delta);
                has_known_delta = true;
            }

            if narrow {
                for (text, prefix) in [
                    (p.name.clone(), "  - "),
                    (format!("{} [{}]", p.state, cand.repo), "    "),
                    (format!("{} → {}", p.installed_ver, cand.version), "    "),
                    (format!("Net delta: {delta_raw}"), "    "),
                ] {
                    for line in wrap_field(&text, prefix, "    ", term_w) {
                        println!("{line}");
                    }
                }
            } else if is_full {
                println!(
                    "  {} {} {} {} {} {} {}",
                    state_str, pkg_str, repo_str, ver_str, csize_padded, isize_padded, delta_11
                );
            } else if is_medium {
                println!(
                    "  {} {} {} {} {} {}",
                    state_str, pkg_str, repo_str, ver_str, csize_padded, delta_10
                );
            } else {
                println!(
                    "  {} {} {} {} {}",
                    state_str, pkg_str, repo_str, ver_str, delta_10
                );
            }
        }
    }

    if !external_updates.is_empty() {
        println!(
            "\n{}",
            format!(
                "External Package Transactions ({}):",
                external_updates.len()
            )
            .bold()
        );

        let rem_ext = avail.saturating_sub(10 + 14 + 3);
        let ext_pkg_w = (rem_ext * 55 / 100).max(18);
        let ext_ver_w = rem_ext.saturating_sub(ext_pkg_w).max(16);

        if !narrow { println!(
            "  {:<10} {:<pw$} {:<14} {:<vw$}",
            "RUNNER",
            "PACKAGE / APP ID",
            "REPO",
            "TARGET VERSION",
            pw = ext_pkg_w,
            vw = ext_ver_w
        ); }
        if !narrow { println!(
            "  {:<10} {:<pw$} {:<14} {:<vw$}",
            "──────────",
            "─".repeat(ext_pkg_w),
            "──────────────",
            "─".repeat(ext_ver_w),
            pw = ext_pkg_w,
            vw = ext_ver_w
        ); }

        for ext in external_updates {
            if narrow {
                for (text, prefix) in [
                    (ext.name.clone(), "  - "),
                    (format!("{} [{}]", ext.runner, ext.repo), "    "),
                    (format!("Target: {}", ext.version), "    "),
                ] {
                    for line in wrap_field(&text, prefix, "    ", term_w) {
                        println!("{line}");
                    }
                }
                continue;
            }
            let repo_display = format!("[{}]", ext.repo);
            let runner_str = format!("{:<10}", ext.runner).cyan();
            let name_str = format!(
                "{:<pw$}",
                truncate_str(&ext.name, ext_pkg_w),
                pw = ext_pkg_w
            )
            .bold();
            let repo_str = format!("{:<14}", truncate_str(&repo_display, 14)).dimmed();
            let ver_str = format!(
                "{:<vw$}",
                truncate_str(&ext.version, ext_ver_w),
                vw = ext_ver_w
            )
            .green();
            println!("  {} {} {} {}", runner_str, name_str, repo_str, ver_str);
        }
    }

    let mut flatpak_count = 0;
    let mut nix_count = 0;
    let mut pipx_count = 0;
    let mut sources_count = 0;
    for ext in external_updates {
        if ext.runner == "Flatpak" {
            flatpak_count += 1;
        } else if ext.runner == "Nix" {
            nix_count += 1;
        } else if ext.runner == "Pipx" {
            pipx_count += 1;
        } else if ext.runner == "Sources" {
            sources_count += 1;
        }
    }

    let mut native_new = 0;
    let mut dependency_count = 0;
    if let Some(details) = &details {
        render_preview_boxes(details.preview, details.explicit_names);
        pacman_count = details.preview.adds.len();
        native_new = details.preview.adds.iter().filter(|p| p.is_new_install()).count();
        dependency_count = partition_new_dependencies(details.preview, details.explicit_names).len();
        aur_count += details.requested.iter().filter(|p| p.manager == "aur" && p.status != RequestedStatus::AlreadyCurrent).count();
        tot_csize = details.preview.adds.iter().map(|p| p.download_size).sum();
        tot_isize = details.preview.adds.iter().map(|p| p.new_isize).sum();
        tot_delta = details.preview.adds.iter().map(|p| p.net_delta()).sum::<i64>() - details.preview.removed_isize;
        // AUR sizes remain unknown and must not masquerade as complete totals.
        has_known_delta = !details.preview.adds.is_empty() || !details.preview.removes.is_empty();
    }
    let card_inner_w = (avail.saturating_sub(4)).clamp(8, 60);
    let unknown_sizes = aur_count > 0 || !external_updates.is_empty();
    let (tot_delta_str, tot_delta_color) = if has_known_delta {
        let (mut text, color) = format_delta_text(tot_delta);
        if unknown_sizes { text.push_str(" + unknown"); }
        (text, color)
    } else {
        ("-".to_string(), colored::Color::BrightBlack)
    };

    let print_card_line = |label: &str, val_str: &str, colored_val: String| {
        let label_w = str_width(label);
        let val_w = str_width(val_str);
        let used = label_w + val_w;
        if used + 2 > card_inner_w {
            for line in wrap_field(&format!("{label}{val_str}"), "", "", card_inner_w - 2) {
                let pad = card_inner_w.saturating_sub(str_width(&line) + 2);
                println!("  │ {line}{} │", " ".repeat(pad));
            }
            return;
        }
        let pad = if card_inner_w >= used + 2 {
            card_inner_w - used - 2
        } else {
            0
        };
        println!("  │ {}{}{} │", label, " ".repeat(pad), colored_val);
    };

    println!("\n  ┌{}┐", "─".repeat(card_inner_w));
    let total_all = pacman_count + aur_count + external_updates.len();
    let pkg_summary = if dependency_count == 0 {
        total_all.to_string()
    } else {
        format!("{total_all} (includes {dependency_count} new deps)")
    };
    print_card_line(
        "📦 Packages to Change  : ",
        &pkg_summary,
        pkg_summary.bold().to_string(),
    );

    if pacman_count > 0 {
        let mut s = package_count_text(pacman_count - native_new, native_new);
        if dependency_count > 0 && dependency_count == native_new {
            s = s.replace("new installs", "new dependencies");
        }
        print_card_line("  • Pacman             : ", &s, s.cyan().to_string());
    }

    if aur_count > 0 {
        let helper_title = match helper.to_lowercase().as_str() {
            "paru" => "Paru",
            "yay" => "Yay",
            _ => helper,
        };
        let label = format!("  • {:<18} : ", helper_title);
        let s = format!("{} updates", aur_count);
        print_card_line(&label, &s, s.yellow().to_string());
    }

    if flatpak_count > 0 {
        let s = format!("{} updates", flatpak_count);
        print_card_line("  • Flatpak            : ", &s, s.blue().to_string());
    }

    if nix_count > 0 {
        let s = format!("{} updates", nix_count);
        print_card_line("  • Nix                : ", &s, s.magenta().to_string());
    }

    if pipx_count > 0 {
        let s = format!("{} updates", pipx_count);
        print_card_line("  • Pipx               : ", &s, s.green().to_string());
    }

    if sources_count > 0 {
        let s = format!("{} updates", sources_count);
        print_card_line("  • Sources            : ", &s, s.cyan().to_string());
    }

    if !held.is_empty() {
        let held_summary = format!("{} packages", held.len());
        print_card_line(
            "⏸ Packages Held Back  : ",
            &held_summary,
            held_summary.yellow().to_string(),
        );
    }
    if let Some(details) = &details {
        if !details.preview.removes.is_empty() {
            let count = details.preview.removes.len().to_string();
            print_card_line("🗑 Packages to Remove  : ", &count, count.red().to_string());
        }
    }

    let dl_summary = summary_size(tot_csize, unknown_sizes);
    print_card_line(
        "📥 Total Download Size : ",
        &dl_summary,
        if dl_summary == "-" {
            "-".dimmed().to_string()
        } else {
            dl_summary.cyan().to_string()
        },
    );

    let inst_summary = summary_size(tot_isize, unknown_sizes);
    print_card_line(
        "💾 Total Install Size  : ",
        &inst_summary,
        if inst_summary == "-" {
            "-".dimmed().to_string()
        } else {
            inst_summary.dimmed().to_string()
        },
    );

    print_card_line(
        "📊 Package Space Delta : ",
        &tot_delta_str,
        if has_known_delta {
            tot_delta_str.color(tot_delta_color).to_string()
        } else {
            tot_delta_str.dimmed().to_string()
        },
    );
    if let Some(cache) = details.as_ref().and_then(|details| details.cache.as_ref()) {
        let size = cache_usage_text(cache);
        // U+1F5C3 (archive box) defaults to text presentation in some terminals,
        // unlike this emoji-presentation folder. Use a predictable two-cell icon.
        print_card_line("📁 Cache Before Update : ", &size, size.dimmed().to_string());
    }
    println!("  └{}┘\n", "─".repeat(card_inner_w));
    if let Some(cache) = details.as_ref().and_then(|details| details.cache.as_ref()).filter(|cache| !cache.unknown_managers.is_empty()) {
        let text = format!("Cache sizes unknown: {}.", cache.unknown_managers.join(", "));
        for line in wrap_field(&text, ":: ", "   ", avail) { println!("{line}"); }
    }

    updates.clone()
}

fn cache_usage_text(usage: &CacheSummary) -> String {
    match (usage.bytes, usage.unknown_managers.is_empty()) {
        (0, false) => "Unknown".into(),
        (bytes, complete) => format!("~{}{}", format_size(bytes.min(i64::MAX as u64) as i64), if complete { "" } else { " + unknown" }),
    }
}

fn package_count_text(changes: usize, new: usize) -> String {
    if new == 0 {
        format!("{changes} upgrades")
    } else if changes == 0 {
        format!("{new} new installs")
    } else {
        format!("{changes} upgrades + {new} new installs")
    }
}

fn summary_size(known: i64, has_unknown: bool) -> String {
    if has_unknown && known == 0 {
        "Unknown".into()
    } else if has_unknown {
        format!("{} + unknown", format_size(known))
    } else {
        format_size(known)
    }
}

pub(crate) fn wrap_field(text: &str, prefix: &str, continuation: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = prefix.to_string();
    for word in crate::utils::sanitize_display_text(text).split_whitespace() {
        let mut remaining = word.to_string();
        if line.len() > prefix.len()
            && str_width(&line) + 1 + str_width(word) > width
        {
            lines.push(line);
            line = continuation.into();
        }
        if !line.ends_with(' ') && !line.is_empty() {
            line.push(' ');
        }
        while !remaining.is_empty() {
            let room = width.saturating_sub(str_width(&line)).max(1);
            let mut used = 0;
            let mut end = 0;
            for (index, ch) in remaining.char_indices() {
                let next = used + char_width(ch);
                if next > room && end != 0 {
                    break;
                }
                used = next;
                end = index + ch.len_utf8();
            }
            line.push_str(&remaining[..end]);
            remaining = remaining[end..].into();
            if !remaining.is_empty() {
                lines.push(line);
                line = continuation.into();
            }
        }
    }
    if !line.trim().is_empty() {
        lines.push(line);
    }
    lines
}

/// Explicitly requested packages (`pin -Syu <pkg...>`) in their own box so
/// they are never confused with routine updates.
pub fn render_requested_box(items: &[RequestedItem]) {
    if items.is_empty() {
        return;
    }
    println!(
        "\n{}",
        format!("🎯 Requested Packages ({}):", items.len()).bold()
    );
    for item in items {
        let manager_str = if item.manager == "aur" {
            "[aur]".yellow()
        } else {
            format!("[{}]", item.repo.as_deref().unwrap_or("repo")).cyan()
        };
        let version_part = match &item.installed_version {
            Some(installed) => format!("{} ➔ {}", installed, item.candidate_version.green()),
            None => format!("➔ {}", item.candidate_version.green()),
        };
        let status_str = match item.status {
            RequestedStatus::NewInstall => "(new install)".green(),
            RequestedStatus::Upgrade => "(upgrade)".green(),
            RequestedStatus::Downgrade => "(downgrade)".red(),
            RequestedStatus::AlreadyCurrent => "(already current; no change)".dimmed(),
        };
        println!(
            "  • {} {} {}  {}",
            item.name.bold(),
            manager_str,
            version_part,
            status_str
        );
    }
}

/// Dependency-expanded additions and removals from the prepared native
/// transaction. Anything here was NOT explicitly requested: it is pulled in
/// automatically by the solver, and approving the plan approves these too.
pub fn render_preview_boxes(
    preview: &TransactionPreview,
    explicit_names: &HashSet<String>,
) {
    let new_deps = partition_new_dependencies(preview, explicit_names);
    if !new_deps.is_empty() {
        let total: i64 = new_deps.iter().map(|p| p.net_delta()).sum();
        let (total_str, total_color) = format_delta_text(total);
        println!(
            "\n{}",
            format!(
                "📦 New Dependencies ({} — installed automatically with this plan):",
                new_deps.len()
            )
            .bold()
        );
        for dep in &new_deps {
            let (delta_str, delta_color) = format_delta_text(dep.net_delta());
            println!(
                "  • {} {} {}  ({})",
                dep.name.bold(),
                format!("[{}]", dep.repo).dimmed(),
                dep.version.green(),
                format!("{:>9}", delta_str).color(delta_color)
            );
        }
        println!(
            "    {} {}",
            "Net growth from new dependencies:".dimmed(),
            total_str.color(total_color)
        );
    }

    let implicit_changes: Vec<_> = preview.adds.iter().filter(|p| !p.is_new_install() && !explicit_names.contains(&p.name)).collect();
    if !implicit_changes.is_empty() {
        println!("\n{}", format!("Additional Dependency Changes ({}):", implicit_changes.len()).bold());
        for dep in implicit_changes {
            for line in wrap_field(&format!("{} [{}] {} → {}", dep.name, dep.repo, dep.old_version.as_deref().unwrap_or("unknown"), dep.version), "  • ", "    ", get_terminal_width()) {
                println!("{line}");
            }
        }
    }

    if !preview.removes.is_empty() {
        println!(
            "\n{}",
            format!("🗑 Removals / Replacements ({}):", preview.removes.len()).bold()
        );
        for (name, version) in &preview.removes {
            println!("  • {} {}  {}", name.bold(), version.dimmed(), "(removed)".red());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_terminal_width_wins_over_stale_columns() {
        assert_eq!(choose_terminal_width(Some(40), Some("80")), 40);
        assert_eq!(choose_terminal_width(None, Some("32")), 32);
        assert_eq!(choose_terminal_width(Some(0), Some("32")), 32);
        assert_eq!(choose_terminal_width(None, Some("0")), 80);
        assert_eq!(choose_terminal_width(None, Some("invalid")), 80);
    }

    #[test]
    fn count_labels_include_new_installs_only_when_present() {
        assert_eq!(package_count_text(41, 7), "41 upgrades + 7 new installs");
        assert_eq!(package_count_text(41, 0), "41 upgrades");
        assert_eq!(package_count_text(0, 7), "7 new installs");
    }

    #[test]
    fn cache_size_is_a_separate_estimate_and_incomplete_scans_are_unknown() {
        assert_eq!(cache_usage_text(&CacheSummary { bytes: 1024, unknown_managers: vec![] }), "~1.0 KiB");
        assert_eq!(cache_usage_text(&CacheSummary { bytes: 1024, unknown_managers: vec!["AUR".into()] }), "~1.0 KiB + unknown");
        assert_eq!(cache_usage_text(&CacheSummary { bytes: 0, unknown_managers: vec!["Flatpak".into()] }), "Unknown");
        assert_eq!(cache_usage_text(&CacheSummary::default()), "~0 B");
    }

    #[test]
    fn unknown_source_and_aur_sizes_are_not_zero_or_complete_totals() {
        assert_eq!(summary_size(0, true), "Unknown");
        assert_eq!(summary_size(1024, true), "1.0 KiB + unknown");
        assert_eq!(summary_size(0, false), "0 B");
        assert_eq!(summary_size(1024, false), "1.0 KiB");
    }

    #[test]
    fn narrow_summary_fields_wrap_without_losing_names_or_values() {
        for width in [24, 32, 40, 60, 80] {
            let lines = wrap_field("github-openai-codex-4309d93a1a84-alpha/openai-codex", "  - ", "    ", width);
            assert!(lines.iter().all(|line| str_width(line) <= width));
            let name = lines.iter().map(|line| line.trim_start().trim_start_matches("- ")).collect::<String>();
            assert_eq!(name, "github-openai-codex-4309d93a1a84-alpha/openai-codex");
        }
    }

    #[test]
    fn test_card_line_alignment() {
        let card_inner_w = 58;
        let test_cases = vec![
            ("📁 Cache Before Update : ", "~0 B"),
            ("📁 Cache Before Update : ", "~1.0 KiB + unknown"),
            ("📦 Packages to Upgrade : ", "1 (0 custom, 1 default)"),
            ("⏸ Packages Held Back  : ", "1 packages"),
            ("📥 Total Download Size : ", "2.30 MiB"),
            ("💾 Total Install Size  : ", "7.60 MiB"),
            ("📊 Net Space Delta     : ", "+601.3 KiB"),
            ("📥 Total Download Size : ", "-"),
            ("💾 Total Install Size  : ", "-"),
            ("📊 Net Space Delta     : ", "-"),
        ];

        let top_border = format!("  ┌{}┐", "─".repeat(card_inner_w));
        let expected_width = str_width(&top_border);

        for (label, val) in test_cases {
            let label_w = str_width(label);
            let val_w = str_width(val);
            let used = label_w + val_w;
            let pad = card_inner_w.saturating_sub(used + 2);
            let line = format!("  │ {}{}{} │", label, " ".repeat(pad), val);
            assert_eq!(
                str_width(&line),
                expected_width,
                "Line '{}' visual width mismatch: got {}, expected {}",
                label,
                str_width(&line),
                expected_width
            );
        }

        // Verify that very long lines never cause integer underflow / panic
        let long_label = "📦 Very long line that exceeds standard width: ";
        let long_val = "12345678901234567890";
        let used = str_width(long_label) + str_width(long_val);
        let pad = card_inner_w.saturating_sub(used + 2);
        assert_eq!(pad, 0);
    }

    #[test]
    fn test_parse_selection_indices() {
        let items = vec![
            "pkgA".to_string(),
            "pkgB".to_string(),
            "pkgC".to_string(),
            "pkgD".to_string(),
        ];

        assert_eq!(parse_selection_indices("", &items), items);
        assert_eq!(parse_selection_indices("all", &items), items);
        assert_eq!(parse_selection_indices("ALL", &items), items);
        assert_eq!(
            parse_selection_indices("none", &items),
            Vec::<String>::new()
        );
        assert_eq!(parse_selection_indices("^", &items), Vec::<String>::new());

        assert_eq!(parse_selection_indices("1 3", &items), vec!["pkgA", "pkgC"]);
        assert_eq!(parse_selection_indices("1-2", &items), vec!["pkgA", "pkgB"]);
        assert_eq!(
            parse_selection_indices("2-4", &items),
            vec!["pkgB", "pkgC", "pkgD"]
        );
        assert_eq!(
            parse_selection_indices("^2", &items),
            vec!["pkgA", "pkgC", "pkgD"]
        );
    }

    #[test]
    fn test_truncate_str() {
        assert_eq!(truncate_str("hello", 10), "hello");
        assert_eq!(truncate_str("hello world", 6), "hello…");
        assert_eq!(truncate_str("hello", 5), "hello");
    }

    #[test]
    fn test_format_repo_name() {
        assert_eq!(format_repo_name("core", 10), "[core]");
        assert_eq!(
            format_repo_name("cachyos-extra-v3", 18),
            "[cachyos-extra-v3]"
        );
        assert_eq!(format_repo_name("cachyos-extra-v3", 14), "[c-extra-v3]");
    }

    #[test]
    fn test_format_version_diff() {
        assert_eq!(format_version_diff("1.0", "1.1", 20), "1.0 ➔ 1.1");
        assert_eq!(
            format_version_diff("3:26.2.2-2", "3:26.2.3-1", 20),
            "26.2.2-2 ➔ 26.2.3-1"
        );
    }

    #[test]
    fn test_colored_padding_alignment() {
        let down_padded = format!("{:<9}", "[down]");
        let default_padded = format!("{:<9}", "[default]");
        assert_eq!(str_width(&down_padded), 9);
        assert_eq!(str_width(&default_padded), 9);
        assert_eq!(down_padded, "[down]   ");
        assert_eq!(default_padded, "[default]");
    }
}
