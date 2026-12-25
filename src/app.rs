//! Application state machine + event loop for the TUI.
//!
//! Screens include menu, add_token, view_accounts, and farming.

use std::io;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::cursor::Show;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;

use crate::config::{save_account, AppConfig};
use crate::core::orchestrator::{Orchestrator, OrchestratorEvent, OrchestratorOptions};
use crate::tui;
use crate::types::AccountState;

/// Which screen is currently shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Menu,
    AddToken,
    ViewAccounts,
    Farming,
}

/// Which add-token input field is focused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputField {
    Token,
    Proxy,
}

pub struct App {
    pub config: AppConfig,
    pub screen: Screen,
    pub menu_index: usize,
    pub token_input: String,
    pub proxy_input: String,
    pub active_field: InputField,
    pub add_token_status: String,
    pub accounts: Vec<AccountState>,
    pub selected_account: usize,
    pub farming_scroll: usize,
    pub expanded_account: Option<usize>,
    pub farm_started: Option<Instant>,
    add_token_success_at: Option<Instant>,
    orchestrator: Option<std::sync::Arc<Orchestrator>>,
    orchestrator_rx: Option<mpsc::UnboundedReceiver<OrchestratorEvent>>,
}

impl App {
    pub fn new(config: AppConfig) -> Result<Self> {
        Ok(Self {
            config,
            screen: Screen::Menu,
            menu_index: 0,
            token_input: String::new(),
            proxy_input: String::new(),
            active_field: InputField::Token,
            add_token_status: String::new(),
            accounts: Vec::new(),
            selected_account: 0,
            farming_scroll: 0,
            expanded_account: None,
            farm_started: None,
            add_token_success_at: None,
            orchestrator: None,
            orchestrator_rx: None,
        })
    }

    /// Run the TUI until the user exits.
    pub async fn run(&mut self) -> Result<()> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        stdout.execute(EnterAlternateScreen)?;
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;

        let result = self.event_loop(&mut terminal).await;

        // Always restore the terminal, even on error.
        if let Some(orch) = self.orchestrator.take() {
            orch.abort();
        }
        let _ = disable_raw_mode();
        let mut out = io::stdout();
        let _ = out.execute(LeaveAlternateScreen);
        let _ = out.execute(Show);
        let _ = terminal.show_cursor();

        result
    }

    async fn event_loop(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    ) -> Result<()> {
        loop {
            terminal.draw(|f| tui::render(f, self))?;

            // TS auto-returns to the menu 1.5s after a successful add.
            if let Some(at) = self.add_token_success_at {
                if at.elapsed() >= Duration::from_millis(1500) {
                    self.add_token_success_at = None;
                    self.add_token_status.clear();
                    self.screen = Screen::Menu;
                }
            }

            // Pull any pending orchestrator events.
            if let Some(rx) = self.orchestrator_rx.as_mut() {
                while let Ok(event) = rx.try_recv() {
                    match event {
                        OrchestratorEvent::Update(accounts) | OrchestratorEvent::Done(accounts) => {
                            self.accounts = accounts;
                        }
                    }
                }
            }

            if crossterm::event::poll(Duration::from_millis(50))? {
                if let Event::Key(key) = crossterm::event::read()? {
                    if key.kind == KeyEventKind::Press {
                        let mut exit = false;
                        self.handle_key(key, &mut exit);
                        if exit {
                            break;
                        }
                    }
                }
            }

            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        Ok(())
    }

    /// Returns `true` via `exit` when the app should quit.
    fn handle_key(&mut self, key: KeyEvent, exit: &mut bool) {
        // Ctrl+C exits from any screen.
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            *exit = true;
            return;
        }

        match self.screen {
            Screen::Menu => self.handle_menu_key(key, exit),
            Screen::AddToken => self.handle_add_token_key(key),
            Screen::ViewAccounts => self.handle_view_accounts_key(key),
            Screen::Farming => self.handle_farming_key(key),
        }
    }

    fn handle_menu_key(&mut self, key: KeyEvent, exit: &mut bool) {
        match key.code {
            KeyCode::Up => {
                self.menu_index = if self.menu_index == 0 {
                    3
                } else {
                    self.menu_index - 1
                };
            }
            KeyCode::Down => {
                self.menu_index = if self.menu_index < 3 {
                    self.menu_index + 1
                } else {
                    0
                };
            }
            KeyCode::Enter => match self.menu_index {
                0 => self.start_farming(),
                1 => {
                    self.token_input.clear();
                    self.proxy_input.clear();
                    self.active_field = InputField::Token;
                    self.add_token_status.clear();
                    self.screen = Screen::AddToken;
                }
                2 => self.screen = Screen::ViewAccounts,
                _ => *exit = true,
            },
            _ => {}
        }
    }

    fn handle_add_token_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.screen = Screen::Menu,
            KeyCode::Tab | KeyCode::Up | KeyCode::Down => {
                self.active_field = match self.active_field {
                    InputField::Token => InputField::Proxy,
                    InputField::Proxy => InputField::Token,
                };
            }
            KeyCode::Enter => self.submit_add_token(),
            KeyCode::Backspace => {
                let field = match self.active_field {
                    InputField::Token => &mut self.token_input,
                    InputField::Proxy => &mut self.proxy_input,
                };
                field.pop();
            }
            KeyCode::Char(c) => {
                if !c.is_ascii() || (c as u32) < 0x20 || (c as u32) > 0x7e {
                    return;
                }
                match self.active_field {
                    InputField::Token => self.token_input.push(c),
                    InputField::Proxy => self.proxy_input.push(c),
                }
            }
            _ => {}
        }
    }

    fn submit_add_token(&mut self) {
        if self.token_input.trim().is_empty() {
            self.add_token_status = "❌ Token cannot be empty!".to_string();
            return;
        }
        let proxy = Some(self.proxy_input.trim()).filter(|p| !p.is_empty());
        match save_account(&self.config.tokens_file, self.token_input.trim(), proxy) {
            Ok(()) => {
                match crate::config::read_config() {
                    Ok(new_cfg) => self.config = new_cfg,
                    Err(e) => {
                        self.add_token_status = format!("❌ Reload failed: {e}");
                        return;
                    }
                }
                self.add_token_status = "✔ Account added successfully!".to_string();
                self.token_input.clear();
                self.proxy_input.clear();
                self.active_field = InputField::Token;
                self.add_token_success_at = Some(Instant::now());
            }
            Err(e) => {
                self.add_token_status = format!("❌ Failed to save: {e}");
            }
        }
    }

    fn handle_view_accounts_key(&mut self, key: KeyEvent) {
        if matches!(key.code, KeyCode::Esc) || key.code == KeyCode::Char('q') {
            self.screen = Screen::Menu;
        }
    }

    fn handle_farming_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                if let Some(orch) = &self.orchestrator {
                    orch.abort();
                }
                self.orchestrator = None;
                self.orchestrator_rx = None;
                self.screen = Screen::Menu;
            }
            KeyCode::Up => {
                if !self.accounts.is_empty() {
                    self.selected_account = if self.selected_account == 0 {
                        self.accounts.len() - 1
                    } else {
                        self.selected_account - 1
                    };
                    self.scroll_to_selected_with_default_viewport();
                }
            }
            KeyCode::Down => {
                self.selected_account = match self.accounts.len() {
                    0 => self.selected_account,
                    n if self.selected_account + 1 < n => self.selected_account + 1,
                    _ => 0,
                };
                self.scroll_to_selected_with_default_viewport();
            }
            KeyCode::Enter => {
                let selected = self.selected_account;
                self.expanded_account = if self.expanded_account == Some(selected) {
                    None
                } else {
                    Some(selected)
                };
                self.scroll_to_selected_with_default_viewport();
            }
            KeyCode::PageUp => {
                self.farming_scroll = self.farming_scroll.saturating_sub(10);
            }
            KeyCode::PageDown => {
                self.farming_scroll = self.farming_scroll.saturating_add(10);
            }
            _ => {}
        }
    }

    /// Keep the selected account fully visible, assuming a conservative viewport
    /// height; the render pass re-clamps with the real terminal height.
    fn scroll_to_selected_with_default_viewport(&mut self) {
        let sections = crate::tui::draw::farming_list_sections(self);
        let scroll = crate::tui::draw::scroll_to_selected(self.selected_account, &sections, 20);
        self.farming_scroll = scroll;
    }

    fn start_farming(&mut self) {
        self.accounts.clear();
        self.farm_started = Some(Instant::now());
        self.screen = Screen::Farming;

        let (orch, rx) = Orchestrator::new(
            self.config.accounts.clone(),
            OrchestratorOptions {
                concurrency: Some(self.config.concurrency),
                request_timeout: Some(self.config.request_timeout),
                gateway_timeout: Some(self.config.gateway_timeout),
                quest_timeout: Some(self.config.quest_timeout),
            },
        );
        self.orchestrator_rx = Some(rx);
        self.orchestrator = Some(orch.clone());
        tokio::spawn(async move {
            orch.run().await;
        });
    }
}
