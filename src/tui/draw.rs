//! Screen rendering functions.
//!
//! Renders each application screen.

use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::{App, InputField};
use crate::types::{AccountState, AccountStatus, QuestStatus};
use crate::utils::helpers::{format_time, get_progress_percentage};

pub const BAR_WIDTH: usize = 20;

fn status_color(status: QuestStatus) -> Color {
    match status {
        QuestStatus::Done => Color::Green,
        QuestStatus::Error => Color::Red,
        QuestStatus::Running => Color::Cyan,
        QuestStatus::Pending => Color::Yellow,
    }
}

fn status_icon(status: QuestStatus) -> &'static str {
    match status {
        QuestStatus::Done => "✔",
        QuestStatus::Error => "✖",
        QuestStatus::Running => "▶",
        QuestStatus::Pending => "⏳",
    }
}

fn account_status_color(status: AccountStatus) -> Color {
    match status {
        AccountStatus::Completed => Color::Green,
        AccountStatus::Error => Color::Red,
        AccountStatus::Farming => Color::Cyan,
        AccountStatus::Initializing | AccountStatus::Connecting | AccountStatus::FetchingQuests => {
            Color::Yellow
        }
    }
}

fn dim_style() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}

// ─── Menu ─────────────────────────────────────────────────────────────────────

pub fn draw_menu(f: &mut Frame, app: &App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Double)
        .border_style(Style::default().fg(Color::Cyan));

    let title = Line::from(vec![Span::styled(
        "🚀 EASY QUEST TUI",
        Style::default()
            .fg(Color::LightCyan)
            .add_modifier(Modifier::BOLD),
    )]);
    let subtitle = Line::from(vec![Span::styled(
        "Live terminal dashboard for Discord Quests",
        dim_style(),
    )]);

    let mut lines = vec![title, subtitle, Line::default()];

    let items = [
        format!(
            "Start Quest Farming ({} account(s) loaded)",
            app.config.accounts.len()
        ),
        "Add Account Token (TUI)".to_string(),
        "View Loaded Accounts".to_string(),
        "Exit".to_string(),
    ];

    for (i, item) in items.iter().enumerate() {
        let selected = i == app.menu_index;
        let style = if selected {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        let marker = if selected { " ▶ " } else { "   " };
        lines.push(Line::from(vec![
            Span::styled(marker, style),
            Span::styled(item.clone(), style),
        ]));
    }

    lines.push(Line::default());
    lines.push(Line::from(vec![Span::styled(
        "Use Up/Down Arrow keys to navigate, press Enter to select.",
        dim_style(),
    )]));

    let p = Paragraph::new(lines).block(block.clone());
    f.render_widget(p, centered_rect(f.area()));
}

fn centered_rect(area: Rect) -> Rect {
    let w = area.width.min(70);
    let h = area.height.min(18);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

// ─── Add Token ────────────────────────────────────────────────────────────────

pub fn draw_add_token(f: &mut Frame, app: &App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Yellow));

    let mut lines: Vec<Line> = vec![
        Line::from(vec![Span::styled(
            "➕ Add Account Token",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )]),
        Line::default(),
    ];

    lines.push(input_row(
        "Discord Token:",
        &app.token_input,
        true,
        "Paste Discord token here...",
        app.active_field == InputField::Token,
    ));
    lines.push(input_row(
        "Proxy URL:",
        &app.proxy_input,
        false,
        "e.g. socks5://127.0.0.1:1080 (optional)",
        app.active_field == InputField::Proxy,
    ));
    lines.push(Line::default());

    if !app.add_token_status.is_empty() {
        lines.push(Line::from(vec![Span::styled(
            app.add_token_status.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )]));
        lines.push(Line::default());
    }

    lines.push(Line::from(vec![Span::styled(
        "Press Tab or Arrow keys to switch fields • Press Enter to Submit • Press Esc to cancel",
        dim_style(),
    )]));

    let p = Paragraph::new(lines).block(block);
    f.render_widget(p, centered_rect(f.area()));
}

fn input_row(
    label: &str,
    value: &str,
    masked: bool,
    placeholder: &str,
    active: bool,
) -> Line<'static> {
    let label_style = if active {
        Style::default()
            .fg(Color::LightCyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray)
    };
    let mut spans = vec![Span::styled(format!("{label} "), label_style)];

    if value.is_empty() {
        spans.push(Span::styled(placeholder.to_string(), dim_style()));
    } else {
        let display = if masked {
            "*".repeat(value.chars().count())
        } else {
            value.to_string()
        };
        let input_style = if active {
            Style::default().fg(Color::LightCyan)
        } else {
            Style::default().fg(Color::White)
        };
        spans.push(Span::styled(display, input_style));
    }

    if active {
        spans.push(Span::styled(
            "|",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ));
    }

    Line::from(spans)
}

// ─── View Accounts ────────────────────────────────────────────────────────────

pub fn draw_view_accounts(f: &mut Frame, app: &App) {
    let title = format!("👤 Loaded Accounts ({})", app.config.accounts.len());
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(Color::Magenta));

    let mut lines: Vec<Line> = Vec::new();
    if app.config.accounts.is_empty() {
        lines.push(Line::from(vec![Span::styled(
            "No accounts loaded! Add a token first.",
            Style::default().fg(Color::Red),
        )]));
    } else {
        for (i, acc) in app.config.accounts.iter().enumerate() {
            // Mirrors TS `acc.token.slice(0, 16) + "..."` exactly.
            let token_preview = {
                let mut s: String = acc.token.chars().take(16).collect();
                s.push_str("...");
                s
            };
            let proxy_text = acc
                .proxy
                .as_deref()
                .map(crate::utils::helpers::mask_proxy)
                .unwrap_or_else(|| "none".to_string());
            let proxy_style = if acc.proxy.is_some() {
                Style::default().fg(Color::Yellow)
            } else {
                Style::default().fg(Color::Gray)
            };
            lines.push(Line::from(vec![
                Span::styled(format!("#{} ", i + 1), Style::default().fg(Color::Cyan)),
                Span::styled(
                    token_preview,
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" | Proxy: ", dim_style()),
                Span::styled(proxy_text, proxy_style),
            ]));
        }
    }
    lines.push(Line::default());
    lines.push(Line::from(vec![Span::styled(
        "Press Esc or Q to return to Menu",
        dim_style(),
    )]));

    let p = Paragraph::new(lines).block(block);
    f.render_widget(p, centered_rect(f.area()));
}

// ─── Farming ──────────────────────────────────────────────────────────────────

pub fn draw_farming(f: &mut Frame, app: &App) {
    let area = f.area();
    let total = area.height.saturating_sub(2);

    // Summary banner at top.
    let banner_height = 7u16;
    let banner_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: banner_height.min(total),
    };
    f.render_widget(summary_banner(app), banner_area);

    // Account cards below.
    let cards_area = Rect {
        x: area.x,
        y: area.y + banner_area.height,
        width: area.width,
        height: total.saturating_sub(banner_area.height),
    };
    let card_lines = account_cards(app);
    let p = Paragraph::new(card_lines)
        .wrap(Wrap { trim: false })
        .block(Block::default());
    f.render_widget(p, cards_area);

    // Bottom hints.
    let mut footer: Vec<Line> = Vec::new();
    let (running, _completed, _failed) = summary_counts(app);
    if running == 0 && !app.accounts.is_empty() {
        footer.push(Line::from(vec![Span::styled(
            "✔ Quest Farming Completed! All accounts processed.",
            Style::default()
                .fg(Color::LightGreen)
                .add_modifier(Modifier::BOLD),
        )]));
    }
    footer.push(Line::from(vec![Span::styled(
        "Press Esc to return to Menu • Use Up/Down Arrows to select accounts • Press Ctrl+C to Exit",
        dim_style(),
    )]));

    let footer_area = Rect {
        x: area.x,
        y: cards_area
            .y
            .saturating_add(cards_area.height)
            .min(area.y.saturating_add(area.height - 2)),
        width: area.width,
        height: 2,
    };
    let fp = Paragraph::new(footer).alignment(Alignment::Left);
    f.render_widget(fp, footer_area);
}

fn summary_counts(app: &App) -> (usize, usize, usize) {
    let mut running = 0;
    let mut completed = 0;
    let mut failed = 0;
    for a in &app.accounts {
        match a.status {
            AccountStatus::Farming
            | AccountStatus::Connecting
            | AccountStatus::FetchingQuests
            | AccountStatus::Initializing => running += 1,
            AccountStatus::Completed => completed += 1,
            AccountStatus::Error => failed += 1,
        }
    }
    (running, completed, failed)
}

fn summary_banner(app: &App) -> Paragraph<'static> {
    let (running, completed, failed) = summary_counts(app);
    let total_quests: usize = app.accounts.iter().map(|a| a.quests.len()).sum();
    let completed_quests: u64 = app.accounts.iter().map(|a| a.completed_count).sum();
    let failed_quests: u64 = app.accounts.iter().map(|a| a.failed_count).sum();

    let elapsed = app.farm_started.map(|t| t.elapsed().as_secs()).unwrap_or(0);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(
            "Easy Quest TUI",
            Style::default()
                .fg(Color::LightCyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" • Multi-Account • Anti-Detect", dim_style()),
        Span::raw("   "),
        Span::styled(format!("⏱ {}", format_time(elapsed)), dim_style()),
    ]));

    let mut row2: Vec<Span> = Vec::new();
    row2.push(Span::styled("👤 ", Style::default()));
    row2.push(Span::styled(
        format!("{} ", app.accounts.len()),
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    ));
    row2.push(Span::raw("accounts   "));
    row2.push(Span::styled(
        format!("▶ {running} running   "),
        Style::default().fg(Color::Cyan),
    ));
    row2.push(Span::styled(
        format!("✔ {completed} done   "),
        Style::default().fg(Color::Green),
    ));
    if failed > 0 {
        row2.push(Span::styled(
            format!("✖ {failed} errors"),
            Style::default().fg(Color::Red),
        ));
    }
    lines.push(Line::from(row2));

    let mut row3: Vec<Span> = Vec::new();
    row3.push(Span::styled("📋 ", Style::default()));
    row3.push(Span::styled(
        format!("{}/{} ", completed_quests + failed_quests, total_quests),
        Style::default().add_modifier(Modifier::BOLD),
    ));
    row3.push(Span::raw("quests   "));
    row3.push(Span::styled(
        format!("✔ {completed_quests} completed   "),
        Style::default().fg(Color::Green),
    ));
    if failed_quests > 0 {
        row3.push(Span::styled(
            format!("✖ {failed_quests} failed"),
            Style::default().fg(Color::Red),
        ));
    }
    lines.push(Line::from(row3));

    Paragraph::new(lines).block(block)
}

fn account_cards(app: &App) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for account in &app.accounts {
        lines.extend(account_card(app, account));
        lines.push(Line::default());
    }
    lines
}

fn account_card(app: &App, account: &AccountState) -> Vec<Line<'static>> {
    let selected = app.selected_account == account.index;
    let acc_status_color = account_status_color(account.status);

    let border_style = if selected {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(acc_status_color)
    };
    let border_char = if selected {
        "╔╗╚╝║═"
    } else {
        "┌┐└┘│─"
    };
    let _ = border_char;

    let mut lines: Vec<Line> = Vec::new();

    // Header row: marker + #N + username + tokenPreview | status
    let header_marker = if selected { "▶ " } else { "  " };
    let header_style = if selected {
        Style::default()
            .fg(Color::LightCyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    };
    let status_text = account.status.as_str().to_uppercase();
    let header = Line::from(vec![
        Span::styled(
            format!("{header_marker}#{}", account.index + 1),
            header_style,
        ),
        Span::raw(" "),
        Span::styled(
            account.username.clone(),
            Style::default().fg(Color::LightGreen),
        ),
        Span::styled(format!(" ({})", account.token_preview), dim_style()),
        Span::raw("   "),
        Span::styled(
            status_text,
            Style::default()
                .fg(acc_status_color)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    lines.push(header);

    // Stats row.
    let elapsed = account
        .started_at
        .signed_duration_since(chrono::Utc::now())
        .num_seconds()
        .unsigned_abs();
    let mut stats: Vec<Span> = Vec::new();
    stats.push(Span::styled(
        format!("ID: {}   ", account.user_id),
        dim_style(),
    ));
    stats.push(Span::styled(
        format!("Proxy: {}   ", account.proxy),
        dim_style(),
    ));
    stats.push(Span::styled(
        format!("⏱ {}   ", format_time(elapsed)),
        dim_style(),
    ));
    stats.push(Span::styled(
        format!("✔ {}", account.completed_count),
        Style::default().fg(Color::Green),
    ));
    if account.failed_count > 0 {
        stats.push(Span::styled(
            format!("   ✖ {}", account.failed_count),
            Style::default().fg(Color::Red),
        ));
    }
    lines.push(Line::from(stats));

    // Error line.
    if account.status == AccountStatus::Error {
        if let Some(msg) = &account.error_message {
            lines.push(Line::from(vec![
                Span::styled("⚠ ", Style::default().fg(Color::Red)),
                Span::styled(msg.clone(), Style::default().fg(Color::Red)),
            ]));
        }
    }

    // Quest rows.
    if !account.quests.is_empty() {
        for quest in &account.quests {
            let remaining_text = if quest.remaining == 0 {
                "Done".to_string()
            } else {
                format_time(quest.remaining)
            };
            let mut row: Vec<Span> = Vec::new();
            row.push(Span::styled(
                format!("{} ", status_icon(quest.status)),
                Style::default().fg(status_color(quest.status)),
            ));
            row.push(Span::styled(
                quest.name.clone(),
                Style::default().add_modifier(Modifier::BOLD),
            ));
            row.push(Span::raw(" "));
            row.push(Span::styled(
                quest.reward.clone(),
                Style::default().fg(Color::Magenta),
            ));
            if quest.status == QuestStatus::Running && quest.remaining > 0 {
                row.push(Span::raw(" ⏳ "));
                row.push(Span::styled(
                    remaining_text,
                    Style::default().fg(Color::LightYellow),
                ));
            }
            lines.push(Line::from(row));

            if quest.status == QuestStatus::Running && quest.total > 0 {
                lines.push(Line::from(progress_bar(quest.remaining, quest.total)));
            }

            if quest.status == QuestStatus::Error {
                if let Some(msg) = &quest.error_message {
                    lines.push(Line::from(vec![
                        Span::styled("  └─ ", Style::default().fg(Color::Red)),
                        Span::styled(msg.clone(), Style::default().fg(Color::Red)),
                    ]));
                }
            }
        }
    } else if account.status != AccountStatus::Initializing
        && account.status != AccountStatus::Connecting
    {
        lines.push(Line::from(vec![Span::styled(
            "  No farmeable quests",
            dim_style(),
        )]));
    }

    // Wrap in border: prefix each line with the border char.
    let mut bordered = Vec::new();
    let hor = if selected { "═" } else { "─" };
    let width = 80usize;
    bordered.push(Line::from(vec![Span::styled(
        format!(
            "{}{}{}",
            if selected { "╔" } else { "┌" },
            hor.repeat(width),
            if selected { "╗" } else { "┐" }
        ),
        border_style,
    )]));
    for line in lines {
        let mut spans = vec![Span::styled(
            if selected { "║ " } else { "│ " },
            border_style,
        )];
        spans.extend(line.spans);
        bordered.push(Line::from(spans));
    }
    bordered.push(Line::from(vec![Span::styled(
        format!(
            "{}{}{}",
            if selected { "╚" } else { "└" },
            hor.repeat(width),
            if selected { "╝" } else { "┘" }
        ),
        border_style,
    )]));

    bordered
}

fn progress_bar(remaining: u64, total: u64) -> Vec<Span<'static>> {
    let pct = get_progress_percentage(remaining, total) as usize;
    let filled = ((pct as f64 * BAR_WIDTH as f64) / 100.0)
        .round()
        .min(BAR_WIDTH as f64) as usize;
    let empty = BAR_WIDTH - filled;
    vec![
        Span::styled("  ", Style::default()),
        Span::styled("█".repeat(filled), Style::default().fg(Color::Cyan)),
        Span::styled("░".repeat(empty), Style::default().fg(Color::Gray)),
        Span::styled(format!(" {}%", pct), Style::default().fg(Color::LightCyan)),
    ]
}
