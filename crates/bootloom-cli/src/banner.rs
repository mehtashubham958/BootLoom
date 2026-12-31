pub const BOLD: &str = "\x1b[1m";
pub const DIM: &str = "\x1b[2m";
pub const RESET: &str = "\x1b[0m";
pub const EMERALD: &str = "\x1b[38;2;52;211;153m";
pub const TEAL: &str = "\x1b[38;2;16;185;129m";
pub const CYAN: &str = "\x1b[38;2;56;189;248m";
pub const SLATE: &str = "\x1b[38;2;226;232;240m";
pub const MUTED: &str = "\x1b[38;2;148;163;184m";
pub const AMBER: &str = "\x1b[38;2;251;191;36m";
pub const RED: &str = "\x1b[38;2;248;113;113m";

/// Multi-line ANSI BootLoom logo (woven emerald/cyan threads inside a USB connector motif) + wordmark.
pub fn logo_lines() -> Vec<String> {
    vec![
        format!(
            "   {SLATE}▄▄▄▄▄▄{RESET}       {EMERALD}____              __  {CYAN}__                           {RESET}"
        ),
        format!(
            "  {SLATE}████████{RESET}    {EMERALD}/ __ )____  ____  / /_{CYAN}/ /   ____  ____  ____ ___    {RESET}"
        ),
        format!(
            "{TEAL}╭─{CYAN}╬{EMERALD}════{CYAN}╬{TEAL}─╮{RESET}   {EMERALD}/ __  / __ \\/ __ \\/ __{CYAN}/ /   / __ \\/ __ \\/ __ `__ \\   {RESET}"
        ),
        format!(
            "{TEAL}│{EMERALD}═{CYAN}╬{EMERALD}════{CYAN}╬{EMERALD}═{TEAL}│{RESET}  {EMERALD}/ /_/ / /_/ / /_/ / /_{CYAN}/ /___/ /_/ / /_/ / / / / / /   {RESET}"
        ),
        format!(
            "{TEAL}╰─{CYAN}╬{EMERALD}════{CYAN}╬{TEAL}─╯{RESET} {EMERALD}/_____/\\____/\\____/\\__/{CYAN}_____/\\____/\\____/_/ /_/ /_/    {RESET}"
        ),
        format!(
            "{TEAL}══════════{RESET} {DIM}{MUTED}UEFI MULTIBOOT SUITE  •  By- Shubham Mehta (github.com/mehtashubham958){RESET}"
        ),
    ]
}

/// Compact 1-line terminal emblem matching the woven USB chip icon + title.
pub fn compact_header_badge() -> String {
    format!(
        "{TEAL}[{EMERALD}═{CYAN}╬{EMERALD}═{TEAL}]{RESET} {BOLD}{EMERALD}Boot{CYAN}Loom{RESET} {DIM}{MUTED}UEFI MULTIBOOT • By- Shubham Mehta{RESET}"
    )
}

/// Print the BootLoom logo banner to stdout (used in `--help` / CLI output).
pub fn print_cli_banner() {
    println!();
    for line in logo_lines() {
        println!("  {line}");
    }
    println!();
}

/// Render a smooth Unicode progress bar gauge (`[██████████░░░░░░] 64%`).
pub fn progress_bar(pct: u8, width: usize) -> String {
    let clamped = pct.min(100) as usize;
    let fill = (clamped * width) / 100;
    let empty = width.saturating_sub(fill);
    format!(
        "{TEAL}[{EMERALD}{}{MUTED}{}{TEAL}]{RESET} {BOLD}{pct:>3}%{RESET}",
        "█".repeat(fill),
        "░".repeat(empty)
    )
}

/// Safely truncate a string cleanly for bounded terminal columns.
pub fn truncate_col(s: &str, max_chars: usize) -> String {
    if max_chars <= 3 {
        return s.chars().take(max_chars).collect();
    }
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}
