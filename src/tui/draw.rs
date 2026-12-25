//! Screen rendering functions.
//!
//! Renders each application screen.

use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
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

    // List viewport between banner bottom and footer top.
    let list_area = Rect {
        x: area.x,
        y: area.y + banner_area.height,
        width: area.width,
        height: total.saturating_sub(banner_area.height),
    };

    let lines = farming_list_lines(app);
    let viewport = list_area.height as usize;
    let scroll = clamp_farming_scroll(app, viewport);
    let end = scroll.saturating_add(viewport).min(lines.len());
    let visible: Vec<Line> = lines[scroll..end].to_vec();
    let p = Paragraph::new(visible).block(Block::default());
    f.render_widget(p, list_area);

    // Bottom hints, pinned to the last two rows.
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
        "Press Esc to return to Menu • Use Up/Down Arrows to select accounts • Press Enter to expand/collapse details • Press Ctrl+C to Exit",
        dim_style(),
    )]));

    let footer_area = Rect {
        x: area.x,
        y: area.y.saturating_add(area.height - 2),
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

/// Line index ranges for each account's collapsed summary row (1 line) plus,
/// when expanded, its full detail lines.
pub(crate) fn farming_list_sections(app: &App) -> Vec<(usize, usize)> {
    let mut sections = Vec::with_capacity(app.accounts.len());
    let mut start = 0usize;
    for account in &app.accounts {
        let len = 1 + if app.expanded_account == Some(account.index) {
            account_card_lines(app, account).len()
        } else {
            0
        };
        sections.push((start, len));
        start += len;
    }
    sections
}

/// Build the full farming list exactly as it is rendered: one collapsed summary
/// line per account, followed by the account's detail lines when expanded.
pub(crate) fn farming_list_lines(app: &App) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for account in &app.accounts {
        lines.push(account_summary_line(app, account));
        if app.expanded_account == Some(account.index) {
            lines.extend(account_card_lines(app, account));
        }
    }
    lines
}

fn account_summary_line(app: &App, account: &AccountState) -> Line<'static> {
    let selected = app.selected_account == account.index;
    let marker = if selected { "▶ " } else { "  " };
    let marker_style = if selected {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let status_text = account.status.as_str().to_uppercase();
    let mut spans = vec![
        Span::styled(marker, marker_style),
        Span::styled(
            format!("#{}", account.index + 1),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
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
                .fg(account_status_color(account.status))
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if account.completed_count > 0 || account.failed_count > 0 {
        spans.push(Span::styled(
            format!(
                "  ✓{} ✖{} quests",
                account.completed_count, account.failed_count
            ),
            Style::default().fg(if account.failed_count > 0 {
                Color::Red
            } else {
                Color::Green
            }),
        ));
    } else {
        spans.push(Span::styled(
            format!("  {} quests", account.quests.len()),
            dim_style(),
        ));
    }
    Line::from(spans)
}

/// Clamp the current scroll to the list length so the visible slice never
/// exceeds the total line count.
pub(crate) fn clamp_farming_scroll(app: &App, viewport_height: usize) -> usize {
    let sections = farming_list_sections(app);
    let total: usize = sections.iter().map(|(_, len)| *len).sum();
    let max_scroll = total.saturating_sub(viewport_height);
    app.farming_scroll.min(max_scroll)
}

/// Pure scroll adjustment: return the smallest scroll offset that keeps the
/// selected account's section start within the viewport.
pub(crate) fn scroll_to_selected(
    selected: usize,
    sections: &[(usize, usize)],
    viewport: usize,
) -> usize {
    let start = sections.get(selected).map(|(s, _)| *s).unwrap_or(0);
    start.saturating_sub(viewport.saturating_sub(1))
}

// ─── Account detail card ─────────────────────────────────────────────────────

/// Inner content of an account card: header row, stats row, error line, quest
/// rows and progress bars — without any border wrapping.
fn account_card_lines(app: &App, account: &AccountState) -> Vec<Line<'static>> {
    let selected = app.selected_account == account.index;
    let acc_status_color = account_status_color(account.status);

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

    lines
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::config::AppConfig;
    use crate::types::{AccountStatus, QuestProgress, QuestStatus};

    fn test_app() -> App {
        let config = AppConfig {
            accounts: Vec::new(),
            concurrency: 1,
            request_timeout: std::time::Duration::from_secs(10),
            gateway_timeout: std::time::Duration::from_secs(10),
            quest_timeout: std::time::Duration::from_secs(60),
            tokens_file: std::path::PathBuf::from("tokens.txt"),
        };
        App::new(config).unwrap()
    }

    fn quest(name: &str, status: QuestStatus) -> QuestProgress {
        QuestProgress {
            id: name.to_string(),
            name: format!("quest {name}"),
            reward: "1 NFT".to_string(),
            remaining: if status == QuestStatus::Done { 0 } else { 120 },
            total: 600,
            status,
            error_message: if status == QuestStatus::Error {
                Some("boom".to_string())
            } else {
                None
            },
        }
    }

    fn account(index: usize, status: AccountStatus, quests: Vec<QuestProgress>) -> AccountState {
        AccountState {
            index,
            token_preview: format!("tok{index}"),
            username: format!("user{index}"),
            user_id: format!("id{index}"),
            status,
            quests,
            started_at: chrono::Utc::now(),
            error_message: if status == AccountStatus::Error {
                Some("account down".to_string())
            } else {
                None
            },
            completed_count: if status == AccountStatus::Completed {
                2
            } else {
                0
            },
            failed_count: if status == AccountStatus::Error { 1 } else { 0 },
            proxy: "1.2.3.4:8080".to_string(),
        }
    }

    #[test]
    fn sections_collapsed_one_line_per_account() {
        let mut app = test_app();
        app.accounts = vec![
            account(
                0,
                AccountStatus::Farming,
                vec![quest("A", QuestStatus::Running)],
            ),
            account(
                1,
                AccountStatus::Completed,
                vec![quest("B", QuestStatus::Done)],
            ),
            account(
                2,
                AccountStatus::Error,
                vec![quest("C", QuestStatus::Error)],
            ),
        ];
        let sections = farming_list_sections(&app);
        assert_eq!(sections, vec![(0, 1), (1, 1), (2, 1)]);
    }

    #[test]
    fn sections_expanded_includes_detail_lines() {
        let mut app = test_app();
        app.accounts = vec![
            account(
                0,
                AccountStatus::Farming,
                vec![quest("A", QuestStatus::Running)],
            ),
            account(
                1,
                AccountStatus::Completed,
                vec![quest("B", QuestStatus::Done)],
            ),
        ];
        app.expanded_account = Some(1);
        let sections = farming_list_sections(&app);
        // Account 1 expanded: header + stats + 1 quest row + progress bar.
        assert_eq!(sections[0], (0, 1));
        assert_eq!(sections[1], (1, 4));
        assert_eq!(sections[1].0 + sections[1].1, 5);
    }

    #[test]
    fn scroll_to_selected_top_middle_bottom() {
        let sections = vec![(0, 1), (1, 1), (2, 1), (3, 1), (4, 1), (5, 1)];
        // Top: first account always visible from the top.
        assert_eq!(scroll_to_selected(0, &sections, 20), 0);
        // Middle: start fits inside a large viewport.
        assert_eq!(scroll_to_selected(2, &sections, 20), 0);
        // Bottom: selection beyond the viewport clamps to the last visible row.
        assert_eq!(scroll_to_selected(5, &sections, 3), 3);
        assert_eq!(scroll_to_selected(4, &sections, 3), 2);
        // Out-of-range selection falls back to the top.
        assert_eq!(scroll_to_selected(99, &sections, 3), 0);
    }

    #[test]
    fn scroll_to_selected_with_expanded_sections() {
        let sections = vec![(0, 1), (1, 5), (6, 1), (7, 1)];
        assert_eq!(scroll_to_selected(1, &sections, 3), 0);
        assert_eq!(scroll_to_selected(3, &sections, 3), 5);
    }

    #[test]
    fn clamp_farming_scroll_never_exceeds_total() {
        let mut app = test_app();
        app.accounts = vec![account(0, AccountStatus::Farming, Vec::new())];
        app.farming_scroll = 100;
        // 1 collapsed line, viewport 20 -> max scroll 0.
        assert_eq!(clamp_farming_scroll(&app, 20), 0);
        app.accounts = vec![account(0, AccountStatus::Farming, Vec::new()); 50];
        app.farming_scroll = 100;
        assert_eq!(clamp_farming_scroll(&app, 20), 30);
        app.farming_scroll = 10;
        assert_eq!(clamp_farming_scroll(&app, 20), 10);
    }

    #[test]
    fn list_lines_collapsed_renders_summary_per_account() {
        let mut app = test_app();
        app.accounts = vec![
            account(
                0,
                AccountStatus::Farming,
                vec![quest("A", QuestStatus::Running)],
            ),
            account(
                1,
                AccountStatus::Completed,
                vec![quest("B", QuestStatus::Done)],
            ),
            account(
                2,
                AccountStatus::Error,
                vec![quest("C", QuestStatus::Error)],
            ),
        ];
        app.selected_account = 1;
        let lines = farming_list_lines(&app);
        assert_eq!(lines.len(), 3);
        let text = lines[1].to_string();
        assert!(text.contains("▶"), "selected account shows marker: {text}");
        assert!(text.contains("#2"));
        assert!(text.contains("user1"));
        assert!(text.contains("COMPLETED"));
        assert!(
            text.contains("✓2"),
            "completed count suffix present: {text}"
        );
        let err_text = lines[2].to_string();
        assert!(err_text.contains("ERROR"));
        assert!(err_text.contains("✖1"));
    }

    #[test]
    fn list_lines_expanded_includes_detail_without_borders() {
        let mut app = test_app();
        app.accounts = vec![
            account(
                0,
                AccountStatus::Farming,
                vec![quest("A", QuestStatus::Running)],
            ),
            account(
                1,
                AccountStatus::Error,
                vec![quest("B", QuestStatus::Error)],
            ),
        ];
        app.expanded_account = Some(1);
        app.selected_account = 1;
        let lines = farming_list_lines(&app);
        // Summary line for each account, plus detail lines for the expanded one.
        assert_eq!(lines.len(), 2 + 5);
        let detail: Vec<String> = lines[2..].iter().map(|l| l.to_string()).collect();
        let joined = detail.join("\n");
        assert!(!joined.contains('╔'), "no top border in expanded detail");
        assert!(!joined.contains('╚'), "no bottom border in expanded detail");
        assert!(
            detail.iter().any(|l| l.contains("quest B")),
            "quest row present"
        );
        assert!(
            detail.iter().any(|l| l.contains("boom")),
            "quest error present"
        );
        assert!(
            detail.iter().any(|l| l.contains("account down")),
            "account error present"
        );
        assert!(
            detail.iter().any(|l| l.contains("ID: id1")),
            "stats row present"
        );
    }

    #[test]
    fn list_lines_no_quests_shows_empty_hint() {
        let mut app = test_app();
        app.accounts = vec![account(0, AccountStatus::Completed, Vec::new())];
        app.expanded_account = Some(0);
        let lines = farming_list_lines(&app);
        assert_eq!(lines.len(), 1 + 3);
        assert!(lines[3].to_string().contains("No farmeable quests"));
    }
}
