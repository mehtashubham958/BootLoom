use crate::banner::{truncate_col, AMBER, BOLD, CYAN, EMERALD, MUTED, RESET, TEAL};
use bootloom_core::IsoCategory;

pub fn box_top(title: &str, w: usize) -> String {
    let inner = w.saturating_sub(4);
    let clean = truncate_col(title, inner);
    let rem = w.saturating_sub(4 + clean.chars().count());
    format!(
        "{TEAL}╭─{BOLD}{CYAN} {clean} {RESET}{TEAL}{}╮{RESET}",
        "─".repeat(rem)
    )
}

pub fn box_row(content: &str, visible_chars: usize, w: usize) -> String {
    let inner = w.saturating_sub(4);
    let pad = inner.saturating_sub(visible_chars);
    format!("{TEAL}│{RESET} {content}{} {TEAL}│{RESET}", " ".repeat(pad))
}

pub fn box_bottom(w: usize) -> String {
    let inner = w.saturating_sub(2);
    format!("{TEAL}╰{}╯{RESET}", "─".repeat(inner))
}

pub fn category_badge(cat: &IsoCategory) -> (&'static str, &'static str) {
    match cat {
        IsoCategory::Linux => (EMERALD, "LIN"),
        IsoCategory::Windows => (CYAN, "WIN"),
        IsoCategory::Rescue => (AMBER, "RSC"),
        IsoCategory::Bsd => ("\x1b[38;2;192;132;252m", "BSD"),
    }
}

#[derive(Clone)]
pub struct WizardField {
    pub key: &'static str,
    pub prompt: String,
    pub value: String,
    pub masked: bool,
    pub choices: Vec<String>,
}

impl WizardField {
    pub fn text(key: &'static str, prompt: impl Into<String>, default: impl Into<String>) -> Self {
        Self {
            key,
            prompt: prompt.into(),
            value: default.into(),
            masked: false,
            choices: Vec::new(),
        }
    }

    pub fn secret(key: &'static str, prompt: impl Into<String>, default: impl Into<String>) -> Self {
        Self {
            key,
            prompt: prompt.into(),
            value: default.into(),
            masked: true,
            choices: Vec::new(),
        }
    }

    pub fn select(key: &'static str, prompt: impl Into<String>, choices: Vec<String>) -> Self {
        let initial = choices.first().cloned().unwrap_or_default();
        Self {
            key,
            prompt: prompt.into(),
            value: initial,
            masked: false,
            choices,
        }
    }

    pub fn cycle_choice(&mut self, forward: bool) {
        if self.choices.is_empty() {
            return;
        }
        let pos = self
            .choices
            .iter()
            .position(|c| c == &self.value)
            .unwrap_or(0);
        let next = if forward {
            (pos + 1) % self.choices.len()
        } else {
            pos.checked_sub(1).unwrap_or(self.choices.len() - 1)
        };
        self.value = self.choices[next].clone();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WizardKind {
    VerifyFlash,
    FormatUsb,
    BackupDrive,
    ComputeHashes,
    TrueFlashPrompt,
    CreateVlnk,
    DeployWtg,
    CreatePersistence,
    ResizePersistence,
    UnattendedWizard,
    VentoyConfigWizard,
    CustomTheme,
    CloudInit,
    SyncFeed,
    LivePkgSearch,
    CreateVault,
    VaultCacheAdd,
    GuidedRescue,
    NetbootDir,
}

pub struct WizardState {
    pub kind: WizardKind,
    pub title: String,
    pub fields: Vec<WizardField>,
    pub step: usize,
}

impl WizardState {
    pub fn value_of(&self, key: &str) -> String {
        self.fields
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.clone())
            .unwrap_or_default()
    }

    pub fn render(&self, frame: &mut String, w: usize) {
        let hdr = format!(
            "{} (Step {}/{})",
            self.title,
            self.step + 1,
            self.fields.len().max(1)
        );
        frame.push_str(&format!("  {}\x1b[K\r\n", box_top(&hdr, w - 4)));

        if let Some(cur) = self.fields.get(self.step) {
            let clean_p = truncate_col(&cur.prompt, w.saturating_sub(16));
            let q = format!("{CYAN}Prompt :{RESET} {clean_p}");
            frame.push_str(&format!(
                "  {}\x1b[K\r\n",
                box_row(&q, ("Prompt : ".len() + clean_p.chars().count()).min(w - 8), w - 4)
            ));

            if cur.choices.is_empty() {
                let raw_shown = if cur.masked {
                    "*".repeat(cur.value.chars().count())
                } else {
                    cur.value.clone()
                };
                let clean_shown = truncate_col(&raw_shown, w.saturating_sub(18));
                let val_plain = format!("Input  : {clean_shown}_");
                let val_col = format!("{EMERALD}Input  :{RESET} {BOLD}{clean_shown}_{RESET}");
                frame.push_str(&format!(
                    "  {}\x1b[K\r\n",
                    box_row(&val_col, val_plain.chars().count().min(w - 8), w - 4)
                ));
            } else {
                let list_preview = cur.choices.join(" | ");
                let opts_line = format!("Choices: {}", truncate_col(&list_preview, w.saturating_sub(18)));
                frame.push_str(&format!(
                    "  {}\x1b[K\r\n",
                    box_row(&format!("{MUTED}{opts_line}{RESET}"), opts_line.chars().count().min(w - 8), w - 4)
                ));
                let clean_val = truncate_col(&cur.value, w.saturating_sub(22));
                let sel_plain = format!("Selected: < {clean_val} >");
                let sel_col = format!("{EMERALD}Selected:{RESET} < {BOLD}{clean_val}{RESET} >");
                frame.push_str(&format!(
                    "  {}\x1b[K\r\n",
                    box_row(&sel_col, sel_plain.chars().count().min(w - 8), w - 4)
                ));
            }

            let nav_hint = if cur.choices.is_empty() {
                "Type text • Backspace erase • Enter = Next/Submit • Esc = Cancel"
            } else {
                "↑/↓/←/→ or Tab cycle choice • Enter = Next/Submit • Esc = Cancel"
            };
            frame.push_str(&format!(
                "  {}\x1b[K\r\n",
                box_row(&format!("{MUTED}{nav_hint}{RESET}"), nav_hint.chars().count().min(w - 8), w - 4)
            ));
        }

        frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
    }
}
