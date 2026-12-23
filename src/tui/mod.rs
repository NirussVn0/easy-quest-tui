//! TUI rendering (ratatui). Mirrors `legacy-typescript/src/ui/components.tsx`.

pub mod draw;

/// Render the current screen for the given app state.
pub fn render(f: &mut ratatui::Frame, app: &crate::app::App) {
    use crate::app::Screen;
    match app.screen {
        Screen::Menu => draw::draw_menu(f, app),
        Screen::AddToken => draw::draw_add_token(f, app),
        Screen::ViewAccounts => draw::draw_view_accounts(f, app),
        Screen::Farming => draw::draw_farming(f, app),
    }
}
